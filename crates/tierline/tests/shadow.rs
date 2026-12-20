//! `shadow`: the evidence of zones that only report, from `run` or `record add` to the verdict.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::process::Output;

use common::{Fixture, lines};
use serde_json::{Value, json};

const CONFIG: &str = "\
repos:
-   repo: local
    hooks:
    -   id: docs
";
const ZONE: &str =
    "kind = \"tool\"\n[select.zones.docs]\nneeds = [\"^docs/guide/\"]\nsafe = [\"^docs/\"]\n";
const NIGHTLY: &str =
    "[periodic.nightly]\ncommand = \"x\"\ncadence = \"daily\"\nmax-age = 1\nblocks = \"release\"\n";

/// A branch that changes only a page the zone of `docs` calls safe.
fn repo(flow: &str) -> Fixture {
    let repo = Fixture::empty();
    repo.git(&["config", "user.name", "t"]);
    repo.git(&["config", "user.email", "t@t"]);
    repo.write(".pre-commit-config.yaml", CONFIG);
    repo.write("dev-flow.toml", flow);
    repo.write("docs/a.md", "old\n");
    repo.commit("base", "2030-01-01T00:00:00Z");
    repo.git(&["switch", "-q", "-c", "work"]);
    repo.write("docs/a.md", "new\n");
    repo.commit("work", "2030-01-02T00:00:00Z");
    repo
}

/// The binary with no settings of this user and a `prek` that always passes.
fn run(repo: &Fixture, args: &[&str]) -> Output {
    let outside = repo.root().parent().unwrap().to_path_buf();
    let bin = outside.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("prek"), "#!/bin/sh\nexit 0\n").unwrap();
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(bin.join("prek"), mode).unwrap();
    let home = outside.display().to_string();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    repo.run_with(
        args,
        &[
            ("HOME", &home),
            ("XDG_CONFIG_HOME", &home),
            ("PATH", &path),
            ("SKIP", ""),
            ("PREK_SKIP", ""),
        ],
    )
}

fn shadow(repo: &Fixture) -> (Value, i32) {
    let done = run(
        repo,
        &["shadow", "--days", "0", "--min-trees", "1", "--json"],
    );
    let code = done.status.code().unwrap();
    let answer: Value = serde_json::from_slice(&done.stdout).unwrap();
    (answer["evidence"].clone(), code)
}

#[test]
fn a_shadow_run_keeps_what_the_zone_would_have_skipped() {
    let repo = repo(&format!("{ZONE}{NIGHTLY}"));
    assert_eq!(shadow(&repo).1, 1);
    let done = run(&repo, &["run", "--tier", "landing", "--base", "main"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let note = repo.git_out(&["notes", "--ref=refs/notes/tierline", "show", "HEAD"]);
    let record: Value = serde_json::from_str(&note).unwrap();
    assert_eq!(record["shadow"]["would_skip"], json!(["docs"]));
    let (found, code) = shadow(&repo);
    assert_eq!(code, 0, "{found}");
    assert_eq!(found["hooks"][0]["passed"], 1);
    assert_eq!(found["map"], record["shadow"]["map"]);
}

#[test]
fn a_full_run_is_no_evidence() {
    let repo = repo(&format!("{ZONE}{NIGHTLY}"));
    let done = run(&repo, &["run", "--tier", "landing"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    assert_eq!(shadow(&repo).0["runs"], 0);
}

#[test]
fn a_saved_selection_carries_the_evidence_into_record_add() {
    let repo = repo(ZONE);
    let done = run(&repo, &["select", "--base", "main"]);
    let selection = repo.root().parent().unwrap().join("selection.json");
    std::fs::write(&selection, lines(&done.stdout).join("\n")).unwrap();
    let hooks = repo.root().parent().unwrap().join("hooks.jsonl");
    std::fs::write(&hooks, "{\"id\":\"docs\",\"result\":\"fail\"}\n").unwrap();
    let selection = selection.display().to_string();
    let hooks = hooks.display().to_string();
    let add = [
        "record",
        "add",
        "--tier",
        "landing",
        "--result",
        "fail",
        "--selection",
        &selection,
        "--hooks",
        &hooks,
    ];
    let done = run(&repo, &add);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let (found, code) = shadow(&repo);
    assert_eq!(code, 1);
    assert_eq!(found["hooks"][0]["missed"].as_array().unwrap().len(), 1);
    assert_eq!(found["hooks"][0]["backed"], false);
    // a selection of another commit says nothing about this one
    repo.commit("more", "2030-01-03T00:00:00Z");
    assert_eq!(run(&repo, &add).status.code(), Some(2));
}

#[test]
fn mixed_zone_modes_enforce_one_zone_and_keep_shadow_evidence_for_the_other() {
    let repo = Fixture::empty();
    repo.git(&["config", "user.name", "t"]);
    repo.git(&["config", "user.email", "t@t"]);
    repo.write(
        ".pre-commit-config.yaml",
        "repos:\n-   repo: local\n    hooks:\n    -   id: docs\n    -   id: py\n",
    );
    repo.write(
        "dev-flow.toml",
        &format!(
            "kind = \"tool\"\n[select]\nmode = \"shadow\"\n\
             [select.zones.docs]\nneeds = [\"^docs/\"]\nsafe = [\"^other/\"]\nmode = \"enforce\"\n\
             [select.zones.py]\nneeds = [\"\\\\.py$\"]\nsafe = [\"^other/\"]\n{NIGHTLY}"
        ),
    );
    repo.write("other/a.txt", "old\n");
    repo.commit("base", "2030-01-01T00:00:00Z");
    repo.git(&["switch", "-q", "-c", "work"]);
    repo.write("other/a.txt", "new\n");
    repo.commit("work", "2030-01-02T00:00:00Z");

    let done = run(&repo, &["run", "--tier", "landing", "--base", "main"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let note = repo.git_out(&["notes", "--ref=refs/notes/tierline", "show", "HEAD"]);
    let record: Value = serde_json::from_str(&note).unwrap();
    assert_eq!(record["deferred"], json!(["docs"]));
    assert_eq!(record["shadow"]["would_skip"], json!(["py"]));
    assert_eq!(
        record["zone_modes"],
        json!({"docs": "enforce", "py": "shadow"})
    );
    let (found, code) = shadow(&repo);
    assert_eq!(code, 1, "{found}");
    let py = found["hooks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|hook| hook["hook"] == "py")
        .unwrap();
    assert_eq!(py["passed"], 1);
    assert_eq!(py["why"], json!([]));
}
