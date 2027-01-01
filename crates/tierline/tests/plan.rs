//! `plan` on real git repos.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use common::{Fixture, lines};
use serde_json::{Value, json};

const FLOW_WITH_SCOPES: &str = "\
kind = \"tool\"
tool = \"0.5.0\"

[tiers]
T2 = \"just q-check\"

[[gate.scopes]]
name = \"docs\"
paths = [\"README.md\", \"docs/**\"]
command = \"just q-docs\"

[[gate.scopes]]
name = \"scripts\"
paths = [\"scripts/**\"]
command = \"just q-scripts\"

[[gate.scopes]]
name = \"crate-alpha\"
paths = [\"crates/alpha/**\"]
command = \"just q-alpha\"
";

fn repo(flow: &str) -> Fixture {
    let repo = Fixture::empty();
    repo.write("dev-flow.toml", flow);
    repo.write("README.md", "# demo\n");
    repo.write("docs/guide.md", "# guide\n");
    repo.write("scripts/check.sh", "#!/bin/sh\nexit 0\n");
    repo.write("crates/alpha/Cargo.toml", "[package]\nname = \"alpha\"\n");
    repo.write("crates/alpha/src/lib.rs", "pub fn a() {}\n");
    repo.write("crates/beta/src/lib.rs", "pub fn b() {}\n");
    repo.write("Cargo.lock", "# lock\n");
    repo.write(".github/workflows/ci.yml", "name: ci\n");
    repo.commit("base", "2030-01-01T00:00:00Z");
    repo.git(&["switch", "-q", "-c", "work"]);
    repo
}

fn commit(repo: &Fixture) {
    repo.commit("work", "2030-01-02T00:00:00Z");
}

fn plan_json(repo: &Fixture, base: &str) -> Value {
    let done = repo.run(&["plan", "--base", base, "--json"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let out = lines(&done.stdout);
    assert_eq!(out.len(), 1, "{out:?}");
    serde_json::from_str(&out[0]).unwrap()
}

#[test]
fn docs_only_diff_selects_docs_scope() {
    let repo = repo(FLOW_WITH_SCOPES);
    repo.write("README.md", "# updated\n");
    repo.write("docs/guide.md", "# updated guide\n");
    commit(&repo);

    let answer = plan_json(&repo, "main");
    assert_eq!(answer["schema_version"], 1);
    assert_eq!(answer["base"], repo.git_out(&["rev-parse", "main"]));
    assert_eq!(answer["head"], repo.git_out(&["rev-parse", "HEAD"]));
    assert_eq!(answer["mode"], "scoped");
    assert_eq!(answer["scope"], "docs");
    assert_eq!(answer["reason"], Value::Null);
    assert_eq!(answer["commands"], json!(["just q-docs"]));
    assert_eq!(answer["scopes"][0]["name"], "docs");
    assert_eq!(answer["explanations"].as_array().unwrap().len(), 2);

    let plain = repo.run(&["plan", "--base", "main"]);
    assert_eq!(plain.status.code(), Some(0), "{plain:?}");
    let stdout = String::from_utf8_lossy(&plain.stdout);
    assert!(stdout.contains("mode: scoped"), "{stdout}");
    assert!(stdout.contains("just q-docs"), "{stdout}");
}

#[test]
fn single_crate_diff_selects_crate_scope() {
    let repo = repo(FLOW_WITH_SCOPES);
    repo.write(
        "crates/alpha/Cargo.toml",
        "[package]\nname = \"alpha\"\nversion = \"0.2.0\"\n",
    );
    repo.write("crates/alpha/src/lib.rs", "pub fn a() -> i32 { 1 }\n");
    commit(&repo);

    let answer = plan_json(&repo, "main");
    assert_eq!(answer["mode"], "scoped");
    assert_eq!(answer["scope"], "crate-alpha");
    assert_eq!(answer["commands"], json!(["just q-alpha"]));
}

#[test]
fn mixed_narrow_scopes_selects_both() {
    let repo = repo(FLOW_WITH_SCOPES);
    repo.write("docs/guide.md", "# changed\n");
    repo.write("scripts/check.sh", "#!/bin/sh\necho ok\n");
    commit(&repo);

    let answer = plan_json(&repo, "main");
    assert_eq!(answer["mode"], "scoped");
    assert_eq!(answer["scope"], Value::Null);
    assert_eq!(answer["commands"], json!(["just q-docs", "just q-scripts"]));
    assert_eq!(answer["scopes"].as_array().unwrap().len(), 2);
}

#[test]
fn mixed_with_unknown_path_falls_back_to_full() {
    let repo = repo(FLOW_WITH_SCOPES);
    repo.write("README.md", "# updated\n");
    repo.write("crates/beta/src/lib.rs", "pub fn b() -> i32 { 2 }\n");
    commit(&repo);

    let answer = plan_json(&repo, "main");
    assert_eq!(answer["mode"], "full");
    assert_eq!(answer["scope"], "full");
    assert_eq!(answer["commands"], json!(["just q-check"]));
    assert!(
        answer["reason"]
            .as_str()
            .unwrap()
            .contains("crates/beta/src/lib.rs")
    );
}

#[test]
fn deleting_lockfile_or_touching_workflow_fails_closed_to_full() {
    let repo = repo(FLOW_WITH_SCOPES);
    std::fs::remove_file(repo.root().join("Cargo.lock")).unwrap();
    commit(&repo);

    let answer = plan_json(&repo, "main");
    assert_eq!(answer["mode"], "full");
    assert_eq!(answer["scope"], "full");
    assert_eq!(answer["commands"], json!(["just q-check"]));
    assert!(answer["reason"].as_str().unwrap().contains("Cargo.lock"));

    std::fs::write(repo.root().join("Cargo.lock"), "# lock\n").unwrap();
    repo.write(".github/workflows/ci.yml", "name: ci\non: [push]\n");
    commit(&repo);

    let wf_answer = plan_json(&repo, "main");
    assert_eq!(wf_answer["mode"], "full");
    assert_eq!(wf_answer["scope"], "full");
    assert!(
        wf_answer["reason"]
            .as_str()
            .unwrap()
            .contains(".github/workflows/ci.yml")
    );
}

#[test]
fn missing_gate_scopes_always_selects_full() {
    let flow = "kind = \"tool\"\n[tiers]\nT2 = \"just q-check\"\n";
    let repo = repo(flow);
    repo.write("docs/guide.md", "# updated\n");
    commit(&repo);

    let answer = plan_json(&repo, "main");
    assert_eq!(answer["mode"], "full");
    assert_eq!(answer["scope"], "full");
    assert_eq!(answer["commands"], json!(["just q-check"]));
}

#[test]
fn full_without_a_full_command_is_an_error() {
    let repo = repo("kind = \"tool\"\n[tiers]\nT2 = \"none\"\n");
    repo.write("docs/guide.md", "# updated\n");
    commit(&repo);

    let done = repo.run(&["plan", "--base", "main", "--json"]);
    assert_eq!(done.status.code(), Some(2), "{done:?}");
}

#[test]
fn a_base_with_no_merge_base_is_refused() {
    let repo = repo(FLOW_WITH_SCOPES);
    repo.git(&["switch", "-q", "--orphan", "alone"]);
    repo.write("dev-flow.toml", FLOW_WITH_SCOPES);
    commit(&repo);

    let done = repo.run(&["plan", "--base", "main", "--json"]);
    assert_eq!(done.status.code(), Some(2), "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(err.contains("no merge base of main and HEAD"), "{err}");
}

#[test]
fn unknown_base_or_invalid_flow_fails_cleanly() {
    let repo = repo(FLOW_WITH_SCOPES);
    let bad_base = repo.run(&["plan", "--base", "does-not-exist", "--json"]);
    assert_eq!(bad_base.status.code(), Some(2));

    repo.write("dev-flow.toml", "kind = \"tool\"\n[[gate.scopes]]\n");
    commit(&repo);
    let bad_flow = repo.run(&["plan", "--base", "main", "--json"]);
    assert_eq!(bad_flow.status.code(), Some(1));
}
