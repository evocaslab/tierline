//! `tierline ci`: the workflow of a dev-flow.toml, its drift check, what it refuses, and that `proof` reads it.

#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::path::PathBuf;
use std::process::Output;

use common::{Fixture, lines};
use yaml_rust2::{Yaml, YamlLoader};

const WORKFLOW: &str = ".github/workflows/tierline.yml";
const SETUP: &str = ".github/actions/tierline-setup/action.yml";
const FLOW: &str = "kind = \"tool\"\n[tiers]\nT2 = \"just q-check\"\n\
    [periodic.nightly]\ncommand = \"just q-nightly\"\ncadence = \"daily\"\nmax-age = 129600\n\
    blocks = \"release\"\ncovers = \"all\"\n";

fn fixture(flow: &str) -> Fixture {
    let fixture = Fixture::empty();
    fixture.write("dev-flow.toml", flow);
    fixture
}

fn ok(fixture: &Fixture, args: &[&str]) -> Output {
    let done = fixture.run(args);
    assert!(done.status.success(), "{args:?}: {done:?}");
    done
}

fn refusal(fixture: &Fixture, args: &[&str], code: i32) -> String {
    let done = fixture.run(args);
    assert_eq!(done.status.code(), Some(code), "{args:?}: {done:?}");
    String::from_utf8(done.stderr).unwrap()
}

fn parsed(fixture: &Fixture) -> Yaml {
    YamlLoader::load_from_str(&fixture.read(WORKFLOW))
        .unwrap()
        .remove(0)
}

/// The `run` strings of a job, in order.
fn run_lines(data: &Yaml, job: &str) -> Vec<String> {
    data["jobs"][job]["steps"]
        .as_vec()
        .unwrap()
        .iter()
        .filter_map(|step| step["run"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn the_workflow_matches_the_golden_file() {
    let fixture = fixture(FLOW);
    fixture.write(SETUP, "name: setup\n");
    ok(&fixture, &["ci"]);
    let now = fixture.read(WORKFLOW);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/tierline.yml");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &now).unwrap();
        return;
    }
    assert_eq!(now, std::fs::read_to_string(&path).unwrap());
}

#[test]
fn a_command_reaches_the_shell_as_the_toml_has_it() {
    let commands = [
        "just q-check",
        "a \"b\" 'c' \\d\\n # no comment: {e} [f] | g > h & i *j %k @l `m` $HOME ${X} é",
        "- not: a list",
        "true",
        "tab\there",
    ];
    for command in commands {
        let toml = toml_string(command);
        let fixture = fixture(&format!(
            "kind = \"tool\"\n[tiers]\nT2 = {toml}\n[periodic.full]\ncommand = {toml}\n\
             cadence = \"weekly\"\nmax-age = 60\nblocks = \"nothing\"\ncovers = \"all\"\n"
        ));
        ok(&fixture, &["ci"]);
        let data = parsed(&fixture);
        // The step before the command sets the committer: `tierline run` records with a git note.
        let landing = run_lines(&data, "landing");
        assert_eq!(landing.len(), 2);
        assert!(landing[0].contains("git config user.email"));
        assert_eq!(landing[1], command);
        assert_eq!(run_lines(&data, "nightly")[2], command);
        assert_eq!(
            data["on"]["schedule"][0]["cron"].as_str(),
            Some("23 2 * * 1")
        );
    }
}

/// A TOML basic string of one line.
fn toml_string(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

#[test]
fn an_empty_tier_gives_no_job_and_no_setup_no_step() {
    let fixture = fixture(&FLOW.replace("\"just q-check\"", "\"none\""));
    ok(&fixture, &["ci"]);
    let data = parsed(&fixture);
    assert!(data["jobs"]["landing"].is_badvalue());
    assert!(!fixture.read(WORKFLOW).contains("tierline-setup"));

    fixture.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[tiers]\nT2 = \"just x\"\n",
    );
    ok(&fixture, &["ci"]);
    let data = parsed(&fixture);
    assert!(data["jobs"]["nightly"].is_badvalue());
    assert!(data["on"]["schedule"].is_badvalue());
}

#[test]
fn what_is_not_safe_is_refused_and_nothing_is_written() {
    let cases = [
        (
            "kind = \"tool\"\n[tiers]\nT2 = \"echo ${{ github.event.pull_request.title }}\"\n",
            "tiers.T2: a command with `${{`",
        ),
        (
            "kind = \"tool\"\n[tiers]\nT2 = \"a\\nb\"\n",
            "tiers.T2: a command must be one line",
        ),
        (
            "kind = \"tool\"\n[tiers]\nT2 = \"a\\u2028b\"\n",
            "tiers.T2: a command must be one line",
        ),
        (
            "kind = \"tool\"\n[periodic.full]\ncommand = \"\"\"a\nb\"\"\"\ncadence = \"daily\"\n\
             max-age = 60\nblocks = \"nothing\"\ncovers = \"all\"\n",
            "periodic.full.command: a command must be one line",
        ),
        ("kind = \"tool\"\n", "nothing to run"),
        ("kind = \"nope\"\n", "dev-flow.toml: kind must be one of"),
    ];
    for (flow, expected) in cases {
        let fixture = fixture(flow);
        let said = refusal(&fixture, &["ci"], 1);
        assert!(said.contains(expected), "{flow}: {said}");
        assert!(!fixture.root().join(WORKFLOW).exists(), "{flow}");
    }
    let second = "[periodic.more]\ncommand = \"x\"\ncadence = \"monthly\"\nmax-age = 60\n\
        blocks = \"nothing\"\ncovers = \"all\"\n";
    let two = fixture(&format!("{FLOW}{second}"));
    let said = refusal(&two, &["ci"], 1);
    assert!(said.contains("found: more, nightly"), "{said}");
    assert!(refusal(&Fixture::empty(), &["ci"], 2).contains("no dev-flow.toml"));
}

#[test]
fn check_names_the_fix_and_a_hand_written_file_is_kept() {
    let fixture = fixture(FLOW);
    assert!(refusal(&fixture, &["ci", "--check"], 1).contains("is missing: run `tierline ci`"));
    assert!(!fixture.root().join(WORKFLOW).exists());
    ok(&fixture, &["ci"]);
    let done = ok(&fixture, &["ci", ".", "--check"]);
    assert_eq!(lines(&done.stdout), [format!("{WORKFLOW} is current")]);
    fixture.replace("dev-flow.toml", "just q-check", "just other");
    assert!(
        refusal(&fixture, &["ci", "--check"], 1)
            .contains("differs from dev-flow.toml: run `tierline ci`")
    );
    ok(&fixture, &["ci"]);
    ok(&fixture, &["ci", "--check"]);

    fixture.write(WORKFLOW, "name: mine\n");
    assert!(refusal(&fixture, &["ci"], 1).contains("was not written by `tierline ci`"));
    assert_eq!(fixture.read(WORKFLOW), "name: mine\n");
}

#[test]
fn proof_reads_the_generated_nightly() {
    let fixture = Fixture::good();
    std::fs::remove_file(fixture.root().join(".github/workflows/nightly.yml")).unwrap();
    fixture.write("dev-flow.toml", FLOW);
    ok(&fixture, &["ci"]);
    fixture.write(".git/nightly.json", "[]");
    let done = fixture.run(&["proof", "--nightly-runs", ".git/nightly.json"]);
    let found = lines(&done.stdout);
    let t4 = "proof t4: unknown: no finished scheduled or manual run can be read of tierline.yml";
    assert!(found.iter().any(|line| line == t4), "{found:#?}");
}
