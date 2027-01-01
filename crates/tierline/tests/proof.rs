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
        r#"[{{"workflowName":"nightly","event":"schedule","conclusion":"{conclusion}","createdAt":"{}"}}]"#,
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
    fixture.write("docs/dev-flow.md", "# Flow\n");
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

/// [`proven`] with a weekly tier and a record of it that is `age` seconds old.
fn weekly(result: &str, age: i64) -> Fixture {
    let fixture = proven();
    let flow = fixture.read("dev-flow.toml");
    fixture.write(
        "dev-flow.toml",
        &format!(
            "{flow}[periodic.weekly]\ncommand = \"x\"\ncadence = \"weekly\"\nmax-age = 1000\nblocks = \"release\"\n"
        ),
    );
    fixture.git(&["config", "user.name", "t"]);
    fixture.git(&["config", "user.email", "t@t"]);
    fixture.commit("tier", "2030-01-02T00:00:00Z");
    let tree = fixture.git_out(&["rev-parse", "HEAD:"]);
    let line = format!(
        r#"{{"schema":"tier-record/1","tree":"{tree}","tier":"weekly","result":"{result}","ts":"{}","deferred":[]}}"#,
        iso(now() - age)
    );
    fixture.git(&[
        "notes",
        "--ref",
        "refs/notes/tierline",
        "append",
        "-m",
        &line,
        "HEAD",
    ]);
    fixture
}

#[test]
fn a_blocking_periodic_tier_must_be_recent_and_green() {
    for (result, age, expected) in [
        ("pass", 60, "proof periodic: ok: passed in time: weekly"),
        (
            "pass",
            2000,
            "proof periodic: fail: periodic.weekly: the last pass is older",
        ),
        (
            "fail",
            60,
            "proof periodic: fail: periodic.weekly failed on ",
        ),
    ] {
        let fixture = weekly(result, age);
        let done = fixture.run(&["proof", "--records", "--nightly-runs", ".git/nightly.json"]);
        let found = lines(&done.stdout);
        assert!(
            found.iter().any(|line| line.starts_with(expected)),
            "{expected}: {found:?}"
        );
    }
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
    says(
        &fixture,
        "proof t4: unknown: no finished scheduled or manual run",
    );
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
fn a_release_cut_recipe_is_judged_like_release() {
    let fixture = proven();
    fixture.replace(
        "justfile",
        "release version: q-check\n",
        "release-cut version: q-check\n",
    );
    let (lines, code) = prove(&fixture);
    let wanted = "proof release: ok: `just release-cut` runs the gate first";
    assert!(lines.iter().any(|line| line == wanted), "{lines:?}");
    assert_eq!(code, 0, "{lines:?}");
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

/// The line of one condition.
fn line_of(fixture: &Fixture, rule: &str) -> String {
    let start = format!("proof {rule}: ");
    let (found, _) = prove(fixture);
    found.into_iter().find(|l| l.starts_with(&start)).unwrap()
}

#[track_caller]
fn not_ok(fixture: &Fixture, rule: &str, case: &str) {
    let line = line_of(fixture, rule);
    assert!(!line.contains(": ok: "), "{case:?} passed: {line}");
}

#[test]
fn release_needs_the_gate_before_the_release_step() {
    let fixture = proven();
    fixture.replace(
        "justfile",
        "release version: q-check\n",
        "release version:\n    ./release.sh\n",
    );
    for script in [
        "set -e\ngit tag v1\nscripts/gate.sh passed\n",
        "set -e\nif [ -n \"$CHECK\" ]; then\n    just q-check\nfi\ngit tag v1\n",
        "set -e\n# run scripts/gate.sh passed first\necho scripts/gate.sh passed\ngit tag v1\n",
        "set -e\njust q-check || true\ngit tag v1\n",
        "just q-check\nset -e\ngit tag v1\n",
    ] {
        fixture.write("release.sh", script);
        not_ok(&fixture, "release", script);
    }
    for recipe in [
        "release version: smoke q-check\n",
        "release version:\n    git tag v1\n    just q-check\n",
        "release version:\n    -just q-check\n    git tag v1\n",
        "release version:\n    {{ version }}\n    just q-check\n",
    ] {
        let justfile = fixture.read("justfile");
        let (head, rest) = justfile.split_once("release version").unwrap();
        let (_, tail) = rest.split_once("smoke:").unwrap();
        fixture.write("justfile", &format!("{head}{recipe}\nsmoke:{tail}"));
        not_ok(&fixture, "release", recipe);
        fixture.write("justfile", &justfile);
    }
}

#[test]
fn release_gate_call_may_only_pass_on_a_failure() {
    let fixture = proven();
    fixture.replace(
        "justfile",
        "release version: q-check\n",
        "release version:\n    ./release.sh\n",
    );
    for tail in ["|| exit 0", "|| exit 1; true", "|| exit 256"] {
        let script = format!("set -e\nscripts/gate.sh passed {tail}\ngit tag v1\n");
        fixture.write("release.sh", &script);
        not_ok(&fixture, "release", &script);
    }
}

#[test]
fn release_without_all_tags_is_unknown() {
    let fixture = proven();
    fixture.replace("justfile", "release version: q-check\n", "ship version:\n");
    fixture.git(&["tag", "-d", "deploy-1"]);
    fixture.git(&["config", "remote.origin.tagOpt", "--no-tags"]);
    says(&fixture, "proof release: unknown: ");
    fixture.git(&["config", "--unset", "remote.origin.tagOpt"]);
    let head = fixture.git_out(&["rev-parse", "HEAD"]);
    fixture.write(".git/shallow", &format!("{head}\n"));
    says(&fixture, "proof release: unknown: ");
}

#[test]
fn t0_needs_a_hook_that_reaches_hook_impl() {
    let fixture = proven();
    for hook in [
        "#!/bin/sh\nexit 0\nexec prek hook-impl -- \"$@\"\n",
        "#!/bin/sh\necho hook-impl\n",
        "#!/bin/sh\necho prek hook-impl\n",
        "#!/bin/sh\nif false; then\n    exec prek hook-impl\nfi\n",
    ] {
        install(&fixture, 0o755, hook);
        not_ok(&fixture, "t0", hook);
    }
}

#[test]
fn t0_does_not_take_the_hook_of_a_parent_repo() {
    let fixture = proven();
    for path in ["AGENTS.md", "justfile", CONFIG_PATH] {
        fixture.write(&format!("sub/{path}"), &fixture.read(path));
    }
    let done = fixture.run(&["proof", "sub"]);
    let found = lines(&done.stdout);
    assert!(found[0].starts_with("proof t0: unknown: "), "{found:#?}");
}

#[test]
fn model_needs_the_linked_page() {
    let fixture = proven();
    std::fs::remove_file(fixture.root().join("docs/dev-flow.md")).unwrap();
    not_ok(&fixture, "model", "a link to no page");
    fixture.replace(
        "AGENTS.md",
        "[dev-flow](docs/dev-flow.md)",
        "no dev-flow.md",
    );
    not_ok(&fixture, "model", "a name without a link");
}

#[test]
fn t4_counts_a_run_by_hand_and_says_so() {
    let fixture = proven();
    let by_hand = nightly("success", 3600).replace("\"schedule\"", "\"workflow_dispatch\"");
    fixture.write(".git/nightly.json", &by_hand);
    let (found, _) = prove(&fixture);
    assert!(
        found
            .iter()
            .any(|line| line.starts_with("proof t4: ok") && line.contains("started by hand")),
        "{found:#?}"
    );
    let pushed = nightly("success", 3600).replace("\"schedule\"", "\"push\"");
    fixture.write(".git/nightly.json", &pushed);
    not_ok(&fixture, "t4", "a run on push");
    let unnamed = nightly("success", 3600).replace("\"event\":\"schedule\",", "");
    fixture.write(".git/nightly.json", &unnamed);
    not_ok(&fixture, "t4", "a run with no event");
}

#[test]
fn time_does_not_pass_over_unreadable_rows() {
    let fixture = proven();
    let good = fixture.read(".git/runs.jsonl");
    let recent = iso(now() - 60);
    let later = iso(now() + 3600);
    for row in [
        format!(r#"{{"ts":"{recent}","tier":"commit","repo":"repo"}}"#),
        format!(r#"{{"ts":"{recent}","tier":"commit","repo":"repo","run_s":"900"}}"#),
        format!(r#"{{"ts":"{recent}","tier":"commit","repo":"repo","run_s":-1}}"#),
        format!(r#"{{"ts":"{later}","tier":"commit","repo":"repo","run_s":1}}"#),
        r#"{"tier":"commit","repo":"repo","run_s":900}"#.to_owned(),
        r#"{"ts":"20"#.to_owned(),
    ] {
        fixture.write(".git/runs.jsonl", &format!("{good}{row}\n"));
        not_ok(&fixture, "time", &row);
    }
}

#[test]
fn a_repo_config_cannot_start_a_program_through_log() {
    let fixture = proven();
    let marker = fixture.root().join(".git/started");
    let program = fixture.root().join(".git/gpg.sh");
    fixture.write(
        ".git/gpg.sh",
        &format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    );
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    fixture.git(&["config", "gpg.program", program.to_str().unwrap()]);
    fixture.git(&["config", "log.showSignature", "true"]);
    // A commit that carries a signature, written by hand: making it starts no program.
    fixture.write(
        ".git/signed",
        &format!(
            "tree {}\nparent {}\nauthor t <t@t> 0 +0000\ncommitter t <t@t> 0 +0000\n\
             gpgsig -----BEGIN PGP SIGNATURE-----\n x\n -----END PGP SIGNATURE-----\n\nsigned\n",
            fixture.git_out(&["rev-parse", "HEAD^{tree}"]),
            fixture.git_out(&["rev-parse", "HEAD"]),
        ),
    );
    let commit = fixture.git_out(&["hash-object", "-t", "commit", "-w", ".git/signed"]);
    fixture.git(&["update-ref", "HEAD", &commit]);
    fixture.write(".git/ships.jsonl", "");
    let done = fixture.run(&["stats", "--log", ".git/ships.jsonl"]);
    assert!(done.status.success(), "{done:?}");
    assert!(!marker.exists(), "git started the repo's gpg.program");
}

#[test]
fn stats_says_na_for_what_a_log_does_not_hold() {
    let fixture = proven();
    fixture.write(
        ".git/ships.jsonl",
        "{\"ts\":\"2030-01-01T00:10:00Z\",\"repo\":\"app\"}\n",
    );
    let done = fixture.run(&["stats", "--log", ".git/ships.jsonl", "--json"]);
    let text = String::from_utf8_lossy(&done.stdout);
    for field in [
        "landed",
        "failed_pct",
        "med_min",
        "waited_pct",
        "congestion_fails",
        "own_fails",
        "held",
        "twice_pct",
    ] {
        assert!(
            text.contains(&format!("\"{field}\":null")),
            "{field}: {text}"
        );
    }
}

#[test]
fn untrusted_text_cannot_write_its_own_lines() {
    let fixture = proven();
    fixture.write(
        ".git/ships.jsonl",
        "{\"ts\":\"2030-01-01T00:10:00Z\",\"repo\":\"a\\nproof t0: ok\\u001b[2J\",\"shipped\":false,\
         \"failed_stage\":\"x\\ny\"}\n",
    );
    let done = fixture.run(&["stats", "--log", ".git/ships.jsonl"]);
    let text = String::from_utf8_lossy(&done.stdout);
    assert!(!text.contains('\u{1b}'), "{text:?}");
    assert!(
        !text.lines().any(|l| l.starts_with("proof t0") || l == "y"),
        "{text}"
    );

    let name = ".github/workflows/nightly\u{1b}[2J.yml";
    fixture.write(name, common::NIGHTLY);
    let (found, _) = prove(&fixture);
    assert!(found.iter().all(|l| !l.contains('\u{1b}')), "{found:#?}");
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

#[test]
fn a_periodic_pass_needs_a_pass_of_every_covered_hook() {
    for (hooks, expected) in [
        (
            r#"[{"id":"lint","result":"skipped"}]"#,
            "proof periodic: fail: periodic.weekly has no pass",
        ),
        ("[]", "proof periodic: fail: periodic.weekly has no pass"),
        (
            r#"[{"id":"lint","result":"pass"}]"#,
            "proof periodic: ok: passed in time: weekly",
        ),
    ] {
        let fixture = weekly("pass", 5000);
        fixture.replace(
            "dev-flow.toml",
            "blocks = \"release\"\n",
            "blocks = \"release\"\ncovers = [\"lint\"]\n",
        );
        let tree = fixture.git_out(&["rev-parse", "HEAD:"]);
        let line = format!(
            r#"{{"schema":"tier-record/1","tree":"{tree}","tier":"weekly","result":"pass","ts":"{}","deferred":[],"hooks":{hooks}}}"#,
            iso(now() - 60)
        );
        fixture.git(&[
            "notes",
            "--ref",
            "refs/notes/tierline",
            "add",
            "-f",
            "-m",
            &line,
            "HEAD",
        ]);
        let done = fixture.run(&["proof", "--records", "--nightly-runs", ".git/nightly.json"]);
        let found = lines(&done.stdout);
        assert!(
            found.iter().any(|line| line.starts_with(expected)),
            "{hooks}: {found:#?}"
        );
    }
}

#[test]
fn a_periodic_pass_that_deferred_a_hook_it_covers_is_no_pass() {
    for (covers, deferred, expected) in [
        (
            "",
            "[\"lint\"]",
            "proof periodic: fail: periodic.weekly has no pass",
        ),
        (
            "covers = [\"lint\"]\n",
            "[\"lint\"]",
            "proof periodic: fail: periodic.weekly has no pass",
        ),
        (
            "covers = [\"lint\"]\n",
            "[\"other\"]",
            "proof periodic: ok: passed in time: weekly",
        ),
    ] {
        let fixture = weekly("pass", 60);
        fixture.replace(
            "dev-flow.toml",
            "blocks = \"release\"\n",
            &format!("blocks = \"release\"\n{covers}"),
        );
        let tree = fixture.git_out(&["rev-parse", "HEAD:"]);
        let line = format!(
            r#"{{"schema":"tier-record/1","tree":"{tree}","tier":"weekly","result":"pass","ts":"{}","deferred":{deferred}}}"#,
            iso(now() - 60)
        );
        fixture.git(&[
            "notes",
            "--ref",
            "refs/notes/tierline",
            "add",
            "-f",
            "-m",
            &line,
            "HEAD",
        ]);
        let done = fixture.run(&["proof", "--records", "--nightly-runs", ".git/nightly.json"]);
        let found = lines(&done.stdout);
        assert!(
            found.iter().any(|line| line.starts_with(expected)),
            "{covers}{deferred} {expected}: {found:?}"
        );
    }
}

#[test]
fn a_nightly_dated_in_the_future_proves_nothing() {
    let fixture = proven();
    fixture.write(".git/nightly.json", &nightly("success", -3600));
    says(
        &fixture,
        "proof t4: unknown: a nightly.yml run is dated in the future",
    );
}

#[test]
fn a_flow_file_that_cannot_be_read_is_not_proven() {
    let fixture = proven();
    fixture.write("dev-flow.toml", "kind = [\n");
    says(&fixture, "proof time: unknown:");
}
