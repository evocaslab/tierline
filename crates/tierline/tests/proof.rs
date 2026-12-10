//! `proof` and `stats` on fixture repos: one test per condition fails with its line.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::time::SystemTime;

use common::{CONFIG_PATH, Fixture, MODEL_PATH, lines};
use tierline_core::time::iso;

const SHIM: &str = "#!/bin/sh\nexec prek hook-impl --hook-type=pre-commit -- \"$@\"\n";

fn now() -> i64 {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    i64::try_from(since.as_secs()).unwrap()
}

fn nightly(conclusion: &str, age: i64) -> String {
    format!(
        r#"[{{"workflowName":"nightly","conclusion":"{conclusion}","createdAt":"{}"}}]"#,
        iso(now() - age)
    )
}

fn runs(tier: &str, seconds: u32, count: usize) -> String {
    format!(
        "{{\"ts\":\"{}\",\"tier\":\"{tier}\",\"run_s\":{seconds},\"repo\":\"repo\"}}\n",
        iso(now() - 60)
    )
    .repeat(count)
}

/// The good fixture with an installed hook, a gated release and green records.
fn proven() -> Fixture {
    let fixture = Fixture::good();
    fixture.replace(
        "justfile",
        "release version:\n",
        "release version: q-check\n",
    );
    install(&fixture, 0o755, SHIM);
    fixture.write(".git/nightly.json", &nightly("success", 3600));
    fixture.write(
        ".git/runs.jsonl",
        &format!("{}{}", runs("commit", 5, 5), runs("landing", 60, 5)),
    );
    fixture
}

fn install(fixture: &Fixture, mode: u32, text: &str) {
    fixture.write(".git/hooks/pre-commit", text);
    let path = fixture.root().join(".git/hooks/pre-commit");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn prove(fixture: &Fixture) -> (Vec<String>, i32) {
    let done = fixture.run(&[
        "proof",
        "--nightly-runs",
        ".git/nightly.json",
        "--runs",
        ".git/runs.jsonl",
    ]);
    (lines(&done.stdout), done.status.code().unwrap())
}

#[track_caller]
fn says(fixture: &Fixture, expected: &str) {
    let (found, code) = prove(fixture);
    assert!(
        found.iter().any(|line| line.starts_with(expected)),
        "no line with {expected:?} in {found:#?}"
    );
    assert_eq!(code, 1);
}

#[test]
fn a_repo_that_follows_the_flow_is_proven() {
    let (found, code) = prove(&proven());
    assert!(
        found.iter().all(|line| line.contains(": ok: ")),
        "{found:#?}"
    );
    assert_eq!((found.len(), code), (6, 0));
}

#[test]
fn t0_needs_an_installed_hook_that_runs_the_config() {
    let fixture = proven();
    std::fs::remove_file(fixture.root().join(".git/hooks/pre-commit")).unwrap();
    says(
        &fixture,
        "proof t0: fail: the pre-commit hook is not installed",
    );
    install(&fixture, 0o755, "#!/bin/sh\n# hook-impl\nexit 0\n");
    says(
        &fixture,
        "proof t0: fail: the installed pre-commit hook does not run",
    );
    install(&fixture, 0o644, SHIM);
    says(
        &fixture,
        "proof t0: fail: the installed pre-commit hook does not run",
    );
    std::fs::remove_file(fixture.root().join(CONFIG_PATH)).unwrap();
    says(&fixture, "proof t0: fail: no .pre-commit-config.yaml");
}

#[test]
fn t2_needs_the_landing_gate() {
    let fixture = proven();
    fixture.replace("justfile", "q-check:\n", "lint:\n");
    fixture.replace("justfile", "just q-check", "just lint");
    fixture.replace("justfile", ": q-check\n", ": lint\n");
    says(&fixture, "proof t2: fail: no `just q-check`");
}

#[test]
fn t4_needs_a_recent_green_nightly() {
    let fixture = proven();
    fixture.write(".git/nightly.json", &nightly("failure", 3600));
    says(
        &fixture,
        "proof t4: fail: the latest nightly.yml run is failure",
    );
    fixture.write(".git/nightly.json", &nightly("success", 48 * 3600));
    says(
        &fixture,
        "proof t4: fail: the latest green nightly.yml run is old",
    );
    fixture.write(".git/nightly.json", "[]");
    says(&fixture, "proof t4: unknown: no finished scheduled run");
    let done = fixture.run(&["proof"]);
    let found = lines(&done.stdout);
    assert!(
        found.contains(&"proof t4: unknown: no nightly record: pass --nightly-runs".to_owned()),
        "{found:#?}"
    );
    std::fs::remove_file(fixture.root().join(".github/workflows/nightly.yml")).unwrap();
    says(&fixture, "proof t4: unknown: no daily `nightly` workflow");
}

#[test]
fn release_needs_a_gate_or_no_release_at_all() {
    let fixture = proven();
    fixture.replace(
        "justfile",
        "release version: q-check\n",
        "release version:\n",
    );
    says(
        &fixture,
        "proof release: unknown: cannot show from the text",
    );
    fixture.replace("justfile", "release version:\n", "ship version:\n");
    says(&fixture, "proof release: fail: has release tags (deploy-1)");
    fixture.git(&["tag", "-d", "deploy-1"]);
    let (found, _) = prove(&fixture);
    assert!(
        found
            .iter()
            .any(|l| l.starts_with("proof release: ok: never releases")),
        "{found:#?}"
    );
}

#[test]
fn release_gate_in_a_strict_script_counts() {
    let fixture = proven();
    fixture.replace(
        "justfile",
        "release version: q-check\n",
        "release version:\n    ./release.sh\n",
    );
    fixture.write(
        "release.sh",
        "set -euo pipefail\nscripts/gate.sh passed || exit 1\n",
    );
    let (found, code) = prove(&fixture);
    assert_eq!(code, 0, "{found:#?}");
}

#[test]
fn model_needs_the_page_and_the_model() {
    let fixture = proven();
    std::fs::remove_file(fixture.root().join(MODEL_PATH)).unwrap();
    says(
        &fixture,
        "proof model: fail: no docs/architecture/dev-flow/atlas.yaml",
    );
    fixture.replace("AGENTS.md", "docs/dev-flow.md", "docs/flow.md");
    says(&fixture, "proof model: fail: AGENTS.md does not link");
}

#[test]
fn time_needs_enough_runs_within_the_limits() {
    let fixture = proven();
    let slow = format!("{}{}", runs("commit", 40, 5), runs("landing", 60, 5));
    fixture.write(".git/runs.jsonl", &slow);
    says(
        &fixture,
        "proof time: fail: over the time budget: commit median 40.0 s",
    );
    let few = format!("{}{}", runs("commit", 5, 5), runs("landing", 60, 4));
    fixture.write(".git/runs.jsonl", &few);
    says(
        &fixture,
        "proof time: unknown: not judged: landing: 4 runs, under 5",
    );
}

#[test]
fn proof_json_has_one_object_per_condition() {
    let done = proven().run(&["proof", "--json"]);
    let found = lines(&done.stdout);
    assert_eq!(found.len(), 6);
    assert!(found[0].starts_with(r#"{"schema_version":1,"rule":"t0","state":"ok""#));
}

#[test]
fn stats_reads_tags_and_a_ship_log() {
    let fixture = proven();
    fixture.git(&["tag", "v1.0.0"]);
    let done = fixture.run(&["stats"]);
    let found = lines(&done.stdout);
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found[1].starts_with("v*              1"), "{found:#?}");

    fixture.write(
        ".git/ships.jsonl",
        "{\"ts\":\"2030-01-01T00:10:00Z\",\"repo\":\"app\",\"branch\":\"a\",\"shipped\":true,\"total_s\":600}\n\
         {\"ts\":\"2030-01-01T00:10:00Z\",\"repo\":\"lib\",\"shipped\":false,\"failed_stage\":\"gate\"}\n",
    );
    let done = fixture.run(&["stats", "--log", ".git/ships.jsonl", "--repo", "app"]);
    let found = lines(&done.stdout);
    let row = found.iter().find(|l| l.starts_with("app ")).unwrap();
    assert!(row.contains("10.0"), "{row}");
    assert!(!found.iter().any(|l| l.starts_with("lib ")), "{found:#?}");

    let done = fixture.run(&["stats", "--log", ".git/ships.jsonl", "--json"]);
    let text = String::from_utf8_lossy(&done.stdout);
    assert!(text.contains(r#""repo":"lib""#), "{text}");
    assert!(text.contains(r#""failed_stage":"gate""#), "{text}");
}

#[test]
fn stats_refuses_a_missing_log_or_a_bad_date() {
    let fixture = Fixture::good();
    for args in [
        ["stats", "--log", "none.jsonl"],
        ["stats", "--since", "soon"],
    ] {
        assert_eq!(fixture.run(&args).status.code(), Some(2), "{args:?}");
    }
}
