//! `time` with what a caller adds: its own limit, seconds of earlier steps, no stop and longer limits by a mark.

#![cfg(unix)]

mod common;

use common::{Fixture, lines};
use serde_json::Value;

/// A repo with a commit limit of `limit` seconds.
fn limited_repo(limit: &str) -> Fixture {
    let repo = Fixture::empty();
    repo.write(
        "dev-flow.toml",
        &format!("kind = \"tool\"\n[budgets]\ncommit = {limit}\n"),
    );
    repo
}

/// `time` of `script` with `flags` and `--result`: the exit code, stderr as lines and the result.
fn timed(repo: &Fixture, flags: &[&str], script: &str) -> (Option<i32>, Vec<String>, Value) {
    let mut args = vec!["time", "--tier", "commit", "--result", "result.json"];
    args.extend_from_slice(flags);
    args.extend_from_slice(&["--", "sh", "-c", script]);
    let done = repo.run_with(&args, &[("TIERLINE_GRACE", "0.2")]);
    // an unreadable result is `null`, on which every assertion about it fails
    let result = serde_json::from_str(&repo.read("result.json")).unwrap_or_default();
    (done.status.code(), lines(&done.stderr), result)
}

fn seconds(result: &Value, key: &str) -> f64 {
    result[key].as_f64().unwrap_or(f64::NAN)
}

/// How many lines say that the run is over twice its limit and not stopped.
fn not_stopped(said: &[String]) -> usize {
    said.iter()
        .filter(|line| line.contains(", not stopped ("))
        .count()
}

#[test]
fn the_callers_limit_replaces_the_one_of_the_file() {
    let repo = limited_repo("15");
    let (code, said, _) = timed(&repo, &["--limit", "0.3"], "sleep 30");
    assert_eq!(code, Some(124), "{said:?}");
    assert!(
        said[0].starts_with("stopped: over twice the commit time limit of 0.3 s ("),
        "{said:?}"
    );
    assert!(said[0].contains("; limit: --limit; "), "{said:?}");
    // also a looser one, above the shared limit
    let (code, said, _) = timed(&limited_repo("0.3"), &["--limit", "60"], "sleep 1.2");
    assert_eq!((code, said), (Some(0), Vec::new()));
}

#[test]
fn load_fair_still_comes_from_the_file_with_a_callers_limit() {
    let repo = Fixture::empty();
    repo.write("dev-flow.toml", "kind = \"tool\"\nload-fair = true\n");
    let done = repo.run_with(
        &[
            "time", "--tier", "commit", "--limit", "0.6", "--", "sleep", "1.5",
        ],
        &[("TIERLINE_LOAD", "8 4")],
    );
    assert_eq!(done.status.code(), Some(0));
    assert!(lines(&done.stderr)[0].starts_with("note: within the commit time limit of 0.6 s"));
}

#[test]
fn spent_seconds_count_against_the_limit_and_not_into_the_result() {
    let repo = limited_repo("2");
    let (code, said, result) = timed(&repo, &["--spent", "3"], "sleep 30");
    assert_eq!(code, Some(124), "{said:?}");
    assert!(
        said[0].contains("s counted, plus 3.0 s of earlier steps)"),
        "{said:?}"
    );
    assert!(seconds(&result, "run_s") < 3.0, "{result}");
    // alone within the limit, over it with the earlier steps
    let (code, said, result) = timed(&repo, &["--spent", "1.5"], "sleep 1");
    assert_eq!(code, Some(0), "{said:?}");
    assert!(
        said[0].starts_with("warning: over the commit time limit of 2 s ("),
        "{said:?}"
    );
    assert!(seconds(&result, "run_s") < 2.0, "{result}");
}

#[test]
fn a_step_after_spent_up_time_still_sees_the_wait_it_starts_with() {
    let repo = limited_repo("1");
    let flags = [
        "--spent",
        "10",
        "--wait-log",
        "gate.log",
        "--wait-open",
        "WAITING",
        "--wait-done",
        "GO",
    ];
    repo.write("gate.log", "WAITING\n");
    let (code, said, result) = timed(&repo, &flags, "sleep 1.5");
    assert_eq!(code, Some(0), "{said:?}");
    assert_eq!(result["stopped"], false);
}

#[test]
fn warn_only_says_once_that_the_run_is_over_twice_the_limit() {
    let (code, said, result) = timed(
        &limited_repo("0.3"),
        &["--warn-only"],
        "sleep 1.8; echo end >&2; exit 3",
    );
    assert_eq!(code, Some(3), "{said:?}");
    assert_eq!(not_stopped(&said), 1, "{said:?}");
    // said while the run goes on, not at its end
    assert!(
        said[0].starts_with(
            "warning: over twice the commit time limit of 0.3 s, not stopped (--warn-only)"
        ),
        "{said:?}"
    );
    assert_eq!(said[1], "end", "{said:?}");
    assert_eq!(result["stopped"], false);
}

#[test]
fn the_run_is_kept_once_the_file_exists() {
    let repo = limited_repo("0.3");
    // the file is made before the limit and gone again after it was seen
    let script = ": >publishing; sleep 0.8; rm publishing; sleep 1";
    let (code, said, _) = timed(&repo, &["--keep-if-exists", "publishing"], script);
    assert_eq!(code, Some(0), "{said:?}");
    assert_eq!(not_stopped(&said), 1, "{said:?}");
    assert!(
        said[0].contains("not stopped (publishing exists)"),
        "{said:?}"
    );
    let (code, said, _) = timed(&repo, &["--keep-if-exists", "publishing"], "sleep 30");
    assert_eq!(code, Some(124), "{said:?}");
}

#[test]
fn a_long_mark_raises_the_limit_from_when_it_is_seen() {
    let repo = limited_repo("0.5");
    let flags = ["--long", "sleep 1.6=20", "--long", "no such step=40"];
    let (code, said, result) = timed(&repo, &flags, "sleep 1.6; :");
    if !cfg!(target_os = "linux") {
        return;
    }
    assert_eq!(code, Some(0), "{said:?}");
    assert_eq!(said, Vec::<String>::new());
    assert_eq!(result["long_seen"], true);
    // a longer limit is still a limit, and the message names it
    let (code, said, _) = timed(&repo, &["--long", "sleep=0.8"], "sleep 30; :");
    assert_eq!(code, Some(124), "{said:?}");
    assert!(
        said[0].starts_with("stopped: over twice the commit time limit of 0.8 s ("),
        "{said:?}"
    );
    assert!(said[0].contains("; limit: --long; "), "{said:?}");
}

#[test]
fn a_mark_that_is_not_seen_changes_nothing() {
    let repo = limited_repo("0.5");
    // a shorter mark does not shorten the limit either
    let (code, said, result) = timed(&repo, &["--long", "no such step=40"], "sleep 30");
    assert_eq!(code, Some(124), "{said:?}");
    assert_eq!(result["long_seen"], false);
    let (_, said, _) = timed(&repo, &["--long", "sleep=0.1"], "sleep 30");
    assert!(said[0].contains("time limit of 0.5 s ("), "{said:?}");
    // without the flag the result has no such field
    let (_, _, result) = timed(&repo, &[], "true");
    assert!(result.get("long_seen").is_none(), "{result}");
}

#[test]
fn wrong_values_are_refused() {
    let repo = Fixture::empty();
    for flags in [
        ["--limit", "0"],
        ["--limit", "inf"],
        ["--spent", "-1"],
        ["--long", "text"],
        ["--long", "=5"],
        ["--long", "text=0"],
    ] {
        let mut args = vec!["time", "--tier", "commit"];
        args.extend_from_slice(&flags);
        args.extend_from_slice(&["--", "true"]);
        assert_eq!(repo.run(&args).status.code(), Some(2), "{flags:?}");
    }
}
