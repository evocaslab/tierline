//! `time` with waits left out of the counted seconds: log markers, queue tickets and the result file.

#![cfg(unix)]

mod common;

use common::{Fixture, lines};
use serde_json::Value;

/// The flags of a wait read from `gate.log`.
const LOG: [&str; 6] = [
    "--wait-log",
    "gate.log",
    "--wait-open",
    "WAITING",
    "--wait-done",
    "GO",
];
/// The flags of a wait read from the tickets in `queue/`.
const QUEUE: [&str; 2] = ["--wait-queue", "queue"];

/// A repo with a commit limit of `limit` seconds and an empty ticket folder.
fn limited_repo(limit: &str) -> Fixture {
    let repo = Fixture::empty();
    repo.write(
        "dev-flow.toml",
        &format!("kind = \"tool\"\n[budgets]\ncommit = {limit}\n"),
    );
    repo.write("queue/readme", "not a ticket\n");
    repo
}

/// `time` of `script` with `flags` and `--result`: the exit code, stderr as one text and the result.
fn timed(repo: &Fixture, flags: &[&str], script: &str) -> (Option<i32>, String, Value) {
    let mut args = vec!["time", "--tier", "commit", "--result", "result.json"];
    args.extend_from_slice(flags);
    args.extend_from_slice(&["--", "sh", "-c", script]);
    let done = repo.run_with(&args, &[("TIERLINE_GRACE", "0.2")]);
    // an unreadable result is `null`, on which every assertion about it fails
    let result = serde_json::from_str(&repo.read("result.json")).unwrap_or_default();
    (done.status.code(), lines(&done.stderr).join("\n"), result)
}

fn seconds(result: &Value, key: &str) -> f64 {
    result[key].as_f64().unwrap_or(f64::NAN)
}

#[test]
fn a_wait_open_in_a_log_is_not_counted() {
    let repo = limited_repo("1");
    let script = "echo WAITING >gate.log; sleep 4; echo GO >>gate.log";
    let (code, said, result) = timed(&repo, &LOG, script);
    assert_eq!(code, Some(0), "{said}");
    // on a slow machine the unsampled end of the run can take the count over the limit
    assert!(
        said.starts_with("note: within the commit time limit of 1 s without its waits (")
            || said.starts_with("warning: over the commit time limit of 1 s ("),
        "{said}"
    );
    assert!(said.contains("s wall, "), "{said}");
    assert!(said.contains("s waited, "), "{said}");
    assert!(said.ends_with("s counted)"), "{said}");
    assert_eq!(result["stopped"], false);
    assert!(seconds(&result, "wall_s") >= 4.0, "{result}");
    assert!(seconds(&result, "waited_s") > 2.0, "{result}");
    assert!(seconds(&result, "run_s") < 2.0, "{result}");
    // the same run without the flags is stopped
    let (code, said, result) = timed(&repo, &[], script);
    assert_eq!(code, Some(124), "{said}");
    assert!(!said.contains("waited"), "{said}");
    assert_eq!(result["stopped"], true);
    assert_eq!(seconds(&result, "waited_s"), 0.0);
}

#[test]
fn a_done_wait_is_counted_again() {
    let repo = limited_repo("0.5");
    let (code, said, result) = timed(
        &repo,
        &LOG,
        "echo WAITING >gate.log; echo GO >>gate.log; sleep 30",
    );
    assert_eq!(code, Some(124), "{said}");
    assert!(
        said.starts_with("stopped: over twice the commit time limit of 0.5 s ("),
        "{said}"
    );
    assert!(said.contains("s waited, "), "{said}");
    assert_eq!(seconds(&result, "waited_s"), 0.0);
    assert!(seconds(&result, "run_s") > 1.0, "{result}");
}

#[test]
fn a_log_that_is_not_there_waits_for_nothing() {
    let (code, said, result) = timed(&limited_repo("0.5"), &LOG, "sleep 30");
    assert_eq!(code, Some(124), "{said}");
    assert_eq!(seconds(&result, "waited_s"), 0.0);
}

#[test]
fn any_of_the_logs_opens_a_wait() {
    let repo = limited_repo("1");
    repo.write("other.log", "GO\n");
    let mut flags = vec!["--wait-log", "other.log"];
    flags.extend_from_slice(&LOG);
    let (code, said, result) = timed(&repo, &flags, "echo WAITING >gate.log; sleep 4");
    assert_eq!(code, Some(0), "{said}");
    assert!(seconds(&result, "waited_s") > 2.0, "{result}");
}

#[test]
fn a_ticket_of_the_run_with_only_a_pipe_reader_beside_it_is_a_wait() {
    let repo = limited_repo("1");
    let script = "sh -c ': >queue/1-$$; sleep 4; rm queue/1-$$' 2>&1 | cat";
    let (code, said, result) = timed(&repo, &QUEUE, script);
    assert_eq!(code, Some(0), "{said}");
    assert!(seconds(&result, "waited_s") > 2.0, "{result}");
    assert!(seconds(&result, "run_s") < 2.0, "{result}");
}

#[test]
fn a_ticket_beside_a_running_step_is_no_wait() {
    let repo = limited_repo("0.5");
    let script = "sh -c ': >queue/1-$$; sleep 30; :' & sleep 30; wait";
    let (code, said, result) = timed(&repo, &QUEUE, script);
    assert_eq!(code, Some(124), "{said}");
    assert_eq!(seconds(&result, "waited_s"), 0.0);
}

#[test]
fn a_ticket_of_another_process_is_no_wait() {
    let repo = limited_repo("0.5");
    repo.write("queue/1-1", "");
    let (code, said, result) = timed(&repo, &QUEUE, "sleep 30; :");
    assert_eq!(code, Some(124), "{said}");
    assert_eq!(seconds(&result, "waited_s"), 0.0);
}

#[test]
fn a_star_stands_for_every_subfolder_also_one_made_during_the_run() {
    let repo = limited_repo("1");
    let script = "mkdir -p slots/a/queue; : >slots/a/queue/1-$$; sleep 4";
    let (code, said, result) = timed(&repo, &["--wait-queue", "slots/*/queue"], script);
    assert_eq!(code, Some(0), "{said}");
    assert!(seconds(&result, "waited_s") > 2.0, "{result}");
}

#[test]
fn the_result_names_the_counted_seconds_and_the_slowest_step() {
    let repo = limited_repo("15");
    let (code, said, result) = timed(&repo, &[], "sleep 1.2; exit 3");
    assert_eq!(code, Some(3), "{said}");
    assert_eq!(said, "");
    assert_eq!(result["schema_version"], 1);
    assert_eq!(result["tier"], "commit");
    assert_eq!(result["stopped"], false);
    assert!(seconds(&result, "run_s") >= 1.2, "{result}");
    assert!(seconds(&result, "wall_s") >= 1.2, "{result}");
    assert_eq!(seconds(&result, "waited_s"), 0.0);
    if cfg!(target_os = "linux") {
        assert_eq!(result["slowest_step"]["name"], "sleep 1.2");
        assert!(result["slowest_step"]["seconds"].as_f64().unwrap() > 0.0);
    }
}

#[test]
fn a_result_that_cannot_be_written_keeps_the_exit_code() {
    let repo = limited_repo("15");
    let done = repo.run(&[
        "time",
        "--tier",
        "commit",
        "--result",
        "no-folder/result.json",
        "--",
        "sh",
        "-c",
        "exit 3",
    ]);
    assert_eq!(done.status.code(), Some(3));
    let said = lines(&done.stderr);
    assert!(
        said[0].starts_with("tierline: --result no-folder/result.json: "),
        "{said:?}"
    );
}

#[test]
fn without_the_new_flags_the_lines_are_as_before() {
    let repo = limited_repo("0.8");
    repo.write("gate.log", "WAITING\n");
    let done = repo.run(&["time", "--tier", "commit", "--", "sleep", "1"]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(lines(&done.stdout), Vec::<String>::new());
    let said = lines(&done.stderr);
    assert_eq!(said.len(), 1, "{said:?}");
    let seconds = said[0]
        .strip_prefix("warning: over the commit time limit of 0.8 s (")
        .and_then(|rest| rest.strip_suffix(" s)"))
        .unwrap();
    assert!(seconds.parse::<f64>().unwrap() >= 1.0, "{said:?}");
}

#[test]
fn a_wait_needs_its_log_and_both_markers() {
    let repo = Fixture::empty();
    for flags in [
        &LOG[..2],
        &LOG[..4],
        &LOG[2..],
        &["--wait-log", "x", "--wait-open", "", "--wait-done", "GO"],
    ] {
        let mut args = vec!["time", "--tier", "commit"];
        args.extend_from_slice(flags);
        args.extend_from_slice(&["--", "true"]);
        assert_eq!(repo.run(&args).status.code(), Some(2), "{flags:?}");
    }
}
