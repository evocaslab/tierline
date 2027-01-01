//! `record` and `proof --records` on real git repos.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::path::Path;
use std::process::Output;
use std::time::SystemTime;

use common::{Fixture, lines};
use serde_json::{Value, json};
use tierline_core::time::iso;

const NOTES: &str = "refs/notes/tierline";
const TRACKING: &str = "refs/notes/remotes/origin/tierline";

fn now() -> i64 {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    i64::try_from(since.as_secs()).unwrap()
}

/// A repo with one commit and an identity of its own.
fn repo() -> Fixture {
    let repo = Fixture::empty();
    identify(&repo);
    repo.write("a.txt", "a\n");
    repo.commit("base", "2030-01-01T00:00:00Z");
    repo
}

fn identify(repo: &Fixture) {
    repo.git(&["config", "user.name", "t"]);
    repo.git(&["config", "user.email", "t@t"]);
}

fn run(repo: &Fixture, args: &[&str]) -> Output {
    // no settings of this user's `git`
    let home = repo.root().parent().unwrap().display().to_string();
    repo.run_with(args, &[("HOME", &home), ("XDG_CONFIG_HOME", &home)])
}

fn add(repo: &Fixture, more: &[&str]) -> Value {
    let args = [&["record", "add"], more].concat();
    let done = run(repo, &args);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    serde_json::from_slice(&done.stdout).unwrap()
}

/// The answer of `record check HEAD --tier landing` and its exit code.
fn check(repo: &Fixture, more: &[&str]) -> (Value, i32) {
    let args = [&["record", "check", "HEAD", "--tier", "landing"], more].concat();
    let done = run(repo, &args);
    let code = done.status.code().unwrap();
    assert!(!done.stdout.is_empty(), "{done:?}");
    (serde_json::from_slice(&done.stdout).unwrap(), code)
}

const PASS: [&str; 4] = ["--tier", "landing", "--result", "pass"];
const FAIL: [&str; 4] = ["--tier", "landing", "--result", "fail"];

/// A record written by hand, so that its time is chosen.
fn note(repo: &Fixture, tier: &str, result: &str, age: i64, deferred: &str) {
    let tree = repo.git_out(&["rev-parse", "HEAD:"]);
    let line = format!(
        r#"{{"schema":"tier-record/1","tree":"{tree}","tier":"{tier}","result":"{result}","ts":"{}","run_s":5,"deferred":{deferred}}}"#,
        iso(now() - age)
    );
    repo.git(&["notes", "--ref", NOTES, "append", "-m", &line, "HEAD"]);
}

#[test]
fn flaky_reports_a_same_tree_retry_and_exits_zero() {
    let repo = repo();
    let tree = repo.git_out(&["rev-parse", "HEAD:"]);
    for (age, result) in [(20, "fail"), (10, "pass")] {
        let line = format!(
            r#"{{"schema":"tier-record/1","tree":"{tree}","tier":"landing","result":"{result}","ts":"{}","deferred":[],"hooks":[{{"id":"lint","result":"{result}","s":2.5}}]}}"#,
            iso(now() - age)
        );
        repo.git(&["notes", "--ref", NOTES, "append", "-m", &line, "HEAD"]);
    }
    let done = run(&repo, &["flaky", "--json"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let answer: Value = serde_json::from_slice(&done.stdout).unwrap();
    assert_eq!(
        answer,
        json!({"schema_version": 1, "hooks": [{"hook": "lint", "trees": [tree], "count": 1, "lost_s": 2.5}]})
    );
    assert_eq!(
        lines(&run(&repo, &["flaky"]).stdout),
        vec![format!("lint: count=1 lost_s=2.5 trees={tree}")]
    );
    let later = run(&repo, &["flaky", "--since", "2099-01-01"]);
    assert_eq!(lines(&later.stdout), vec!["No flaky hooks found."]);
}

#[test]
fn a_declared_periodic_tier_is_recorded_and_an_unknown_name_is_refused() {
    let repo = repo();
    let args = ["record", "add", "--tier", "weekly", "--result", "pass"];
    assert_eq!(run(&repo, &args).status.code(), Some(2));
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[periodic.weekly]\ncommand = \"x\"\ncadence = \"weekly\"\nmax-age = 1\nblocks = \"release\"\n",
    );
    repo.commit("tier", "2030-01-02T00:00:00Z");
    let added = add(&repo, &["--tier", "weekly", "--result", "pass"]);
    assert_eq!(added["tier"], "weekly");
}

#[test]
fn add_writes_the_line_it_prints() {
    let repo = repo();
    let written = add(&repo, &PASS);
    assert_eq!(written["schema"], "tier-record/1");
    assert_eq!(written["commit"], repo.git_out(&["rev-parse", "HEAD"]));
    assert_eq!(written["tree"], repo.git_out(&["rev-parse", "HEAD:"]));
    assert_eq!(written["deferred"], json!([]));
    assert!(written.get("machine").is_none(), "{written}");
    let stored = repo.git_out(&["notes", "--ref", NOTES, "show", "HEAD"]);
    assert_eq!(serde_json::from_str::<Value>(&stored).unwrap(), written);

    let more = [
        "--deferred",
        "x",
        "y",
        "--machine",
        "m1",
        "--run-s",
        "2.5",
        "--ran",
        "3",
    ];
    let second = add(&repo, &[&PASS[..], &more].concat());
    assert_eq!(second["deferred"], json!(["x", "y"]));
    assert_eq!(second["machine"], "m1");
    assert_eq!((&second["run_s"], &second["ran"]), (&json!(2.5), &json!(3)));
    let (answer, code) = check(&repo, &[]);
    assert_eq!(answer["records"].as_array().unwrap().len(), 2);
    assert_eq!((code, &answer["deferred"]), (0, &json!([])));
    repo.write(".git/info/exclude", "sub/\n");
    repo.write("sub/x", "");
    assert_eq!(check(&repo, &["--dir", "sub"]).1, 0);
}

#[test]
fn a_record_made_in_one_clone_passes_the_check_in_another() {
    let first = repo();
    let dir = first.root().parent().unwrap().to_owned();
    let bare = dir.join("bare.git");
    let bare = bare.to_str().unwrap();
    first.git(&["init", "-q", "--bare", bare]);
    first.git(&["remote", "add", "origin", bare]);
    first.git(&["push", "-q", "origin", "main"]);
    let second = Fixture::empty();
    identify(&second);
    second.git(&["remote", "add", "origin", bare]);
    second.git(&["fetch", "-q", "origin"]);
    second.git(&["reset", "-q", "--hard", "origin/main"]);

    add(&first, &PASS);
    first.git(&["push", "-q", "origin", NOTES]);
    assert_eq!(check(&second, &[]).1, 1);
    let refspec = format!("+{NOTES}:{TRACKING}");
    second.git(&["fetch", "-q", "origin", &refspec]);
    // twice: the same line stays one
    for _ in 0..2 {
        let done = run(&second, &["record", "merge", TRACKING]);
        assert_eq!(done.status.code(), Some(0), "{done:?}");
    }
    let (answer, code) = check(&second, &[]);
    assert_eq!((code, &answer["ok"]), (0, &json!(true)), "{answer}");
    assert_eq!(answer["records"].as_array().unwrap().len(), 1);

    // both sides wrote: the merge keeps each line once
    add(&second, &FAIL);
    add(&first, &["--tier", "nightly", "--result", "pass"]);
    first.git(&["push", "-q", "origin", NOTES]);
    second.git(&["fetch", "-q", "origin", &refspec]);
    let done = run(&second, &["record", "merge", TRACKING]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let note = second.git_out(&["notes", "--ref", NOTES, "show", "HEAD"]);
    assert_eq!(note.lines().filter(|l| !l.is_empty()).count(), 3, "{note}");
    second.git(&["push", "-q", "origin", NOTES]);
}

#[test]
fn a_pass_holds_for_the_tree_and_not_for_another() {
    let repo = repo();
    add(&repo, &PASS);
    // another commit, the same tree
    repo.commit("empty", "2030-01-02T00:00:00Z");
    assert_eq!(check(&repo, &[]).1, 0);
    repo.write("a.txt", "b\n");
    repo.commit("change", "2030-01-03T00:00:00Z");
    let (answer, code) = check(&repo, &[]);
    assert_eq!(code, 1);
    assert_eq!(answer["records"], json!([]));
}

#[test]
fn a_fail_and_a_pass_count_by_their_order() {
    let repo = repo();
    note(&repo, "landing", "pass", 100, "[]");
    note(&repo, "landing", "fail", 50, "[]");
    assert_eq!(check(&repo, &[]).1, 1);
    note(&repo, "landing", "pass", 10, r#"["x"]"#);
    assert_eq!(check(&repo, &["--allow-deferred"]).1, 1);
    note(&repo, "landing", "pass", 5, "[]");
    assert_eq!(check(&repo, &[]).1, 0);
    add(&repo, &FAIL);
    assert_eq!(check(&repo, &[]).1, 1);
}

#[test]
fn a_selective_pass_is_no_full_pass() {
    let repo = repo();
    add(&repo, &[&PASS[..], &["--deferred", "docs"]].concat());
    let (answer, code) = check(&repo, &[]);
    assert_eq!((code, &answer["deferred"]), (1, &json!(["docs"])));
    assert_eq!(check(&repo, &["--allow-deferred"]).1, 0);
}

#[test]
fn a_bad_line_and_a_missing_ref_are_no_proof() {
    let repo = repo();
    let (answer, code) = check(&repo, &[]);
    assert_eq!(code, 1);
    assert_eq!(answer["reason"], format!("no {NOTES}"));
    let tree = repo.git_out(&["rev-parse", "HEAD:"]);
    let cut = format!(r#"{{"schema":"tier-record/1","tree":"{tree}","tier":"landing""#);
    repo.git(&["notes", "--ref", NOTES, "append", "-m", &cut, "HEAD"]);
    let (answer, code) = check(&repo, &[]);
    assert_eq!((code, &answer["unreadable"]), (1, &json!(1)));
    add(&repo, &PASS);
    assert_eq!(check(&repo, &[]).1, 0);
}

#[test]
fn a_pass_is_not_recorded_over_changes() {
    let repo = repo();
    repo.write("new.txt", "x\n");
    let done = run(&repo, &[&["record", "add"], &PASS[..]].concat());
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    assert_eq!(check(&repo, &[]).1, 1);
    // a failure is worth keeping all the same
    add(&repo, &FAIL);
}

#[test]
fn a_note_that_cannot_be_committed_names_the_missing_identity() {
    let repo = Fixture::empty();
    // never a name guessed from the machine
    repo.git(&["config", "user.useConfigOnly", "true"]);
    repo.write("a.txt", "a\n");
    repo.commit("base", "2030-01-01T00:00:00Z");
    let done = run(&repo, &[&["record", "add"], &PASS[..]].concat());
    assert_eq!(done.status.code(), Some(2), "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(err.contains("user.name and user.email"), "{err}");
}

#[test]
fn wrong_usage_is_refused() {
    let repo = repo();
    for args in [
        &["record", "merge", TRACKING][..],
        &["record", "merge", "refs/heads/main"],
        &["record", "check", "nowhere", "--tier", "landing"],
        &["record", "add", "--tier", "other", "--result", "pass"],
        &[
            "record", "add", "--tier", "landing", "--result", "pass", "--ref", "x",
        ],
    ] {
        let done = run(&repo, args);
        assert_eq!(done.status.code(), Some(2), "{args:?}: {done:?}");
    }
    assert!(!Path::new(&repo.root().join(".git/refs/notes")).exists());
}

#[test]
fn a_selection_that_is_missing_or_broken_is_refused_and_nothing_is_recorded() {
    let repo = repo();
    // outside the checkout: a file in it would be a change of the work tree
    let outside = repo.root().parent().unwrap().to_path_buf();
    let broken = outside.join("broken.json");
    std::fs::write(&broken, "not json").unwrap();
    for (path, why) in [
        (outside.join("missing.json"), "(os error 2)"),
        (broken, "line 1 column"),
    ] {
        let path = path.display().to_string();
        let args = [&["record", "add", "--selection", &path], &PASS[..]].concat();
        let done = run(&repo, &args);
        assert_eq!(done.status.code(), Some(2), "{done:?}");
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(
            err.contains(&format!("{path}: ")) && err.contains(why),
            "{err}"
        );
    }
    assert!(!repo.root().join(".git/refs/notes").exists());
}

/// The line of `deferred` in `proof --records`.
fn deferred(repo: &Fixture) -> String {
    let done = run(repo, &["proof", "--records"]);
    lines(&done.stdout)
        .into_iter()
        .find(|line| line.starts_with("proof deferred: "))
        .unwrap()
}

#[track_caller]
fn says(repo: &Fixture, start: &str) {
    let line = deferred(repo);
    assert!(
        line.starts_with(&format!("proof deferred: {start}")),
        "{line}"
    );
}

/// A commit made `age` seconds ago that changes the tree.
fn change(repo: &Fixture, text: &str, age: i64) {
    repo.write("a.txt", text);
    repo.commit(text, &iso(now() - age));
}

#[test]
fn deferred_hooks_must_meet_a_full_run_within_a_night() {
    let repo = repo();
    says(&repo, "unknown: no refs/notes/tierline");
    change(&repo, "one", 9 * 86_400);
    note(&repo, "landing", "pass", 100, r#"["x"]"#);
    says(
        &repo,
        "unknown: no commit of the default branch has a green full run",
    );
    // a green nightly covers its commit
    note(&repo, "nightly", "pass", 50, "[]");
    says(&repo, "ok: nothing open");
    change(&repo, "two", 3600);
    note(&repo, "landing", "pass", 30, r#"["x"]"#);
    says(&repo, "ok: 1 open: ");
    // a red nightly is not covered by the green one before it
    note(&repo, "nightly", "fail", 20, "[]");
    says(&repo, "fail: a run of ");
    note(&repo, "nightly", "pass", 10, "[]");
    says(&repo, "ok: nothing open");
    change(&repo, "three", 3 * 86_400);
    says(&repo, "fail: open longer than a night: 1 open: ");
}

#[test]
fn proof_says_that_records_were_not_asked_for() {
    let repo = repo();
    let without = lines(&run(&repo, &["proof"]).stdout);
    assert_eq!(without.len(), 6, "{without:#?}");
    add(&repo, &PASS);
    let with = lines(&run(&repo, &["proof"]).stdout);
    assert_eq!(
        with[6],
        "proof deferred: unknown: there are tier records: pass --records"
    );
    let done = run(&repo, &["proof", "--records", "--runs", "x"]);
    assert_eq!(done.status.code(), Some(2), "{done:?}");
}

#[test]
fn proof_times_the_runs_of_the_records() {
    let repo = repo();
    for age in 1..=5 {
        note(&repo, "landing", "pass", age, "[]");
        note(&repo, "commit", "pass", age, "[]");
    }
    let found = lines(&run(&repo, &["proof", "--records"]).stdout);
    let time = found
        .iter()
        .find(|l| l.starts_with("proof time: "))
        .unwrap();
    assert!(
        time.starts_with("proof time: ok: commit median 5.0 s"),
        "{time}"
    );
    let none = lines(&run(&repo, &["proof", "--records=refs/notes/none"]).stdout);
    assert!(
        none.contains(&"proof time: unknown: no refs/notes/none".to_owned()),
        "{none:#?}"
    );
}

#[test]
fn hook_results_are_recorded_and_feed_the_shard_times() {
    let repo = repo();
    repo.write(
        ".pre-commit-config.yaml",
        "repos:\n  - repo: local\n    hooks:\n      - {id: a, name: a, language: system, entry: x}\n",
    );
    repo.commit("hooks", "2030-01-02T00:00:00Z");
    for (seconds, result) in [(1, "pass"), (9, "pass"), (500, "fail"), (5, "pass")] {
        repo.write(
            ".git/hooks.jsonl",
            &format!("{{\"id\":\"a\",\"result\":\"{result}\",\"s\":{seconds}}}\n"),
        );
        let added = add(
            &repo,
            &[&PASS[..], &["--hooks", ".git/hooks.jsonl"]].concat(),
        );
        assert_eq!(added["hooks"][0]["result"], result);
    }
    let done = run(
        &repo,
        &[
            "shard",
            "--times-from-records",
            "20",
            "--cores",
            "2",
            "--shards",
            "1",
        ],
    );
    let out = String::from_utf8_lossy(&done.stdout);
    // the median of the passes 1, 9 and 5; the failed 500 does not count
    assert!(out.contains("\"predicted_s\":5.0"), "{done:?}");

    repo.write(".git/bad.jsonl", "{\"id\":\"a\",\"result\":\"ok\"}\n");
    let args = [
        &["record", "add"],
        &PASS[..],
        &["--hooks", ".git/bad.jsonl"],
    ]
    .concat();
    assert_eq!(run(&repo, &args).status.code(), Some(2));
}

#[test]
fn a_recorded_pass_that_ran_no_hook_proves_nothing() {
    let repo = repo();
    add(&repo, &[&PASS[..], &["--ran", "0"]].concat());
    let done = run(&repo, &["record", "check", "HEAD", "--tier", "landing"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(out.contains("ran no hook"), "{out}");
}
