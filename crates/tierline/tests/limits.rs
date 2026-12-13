//! `budget`, `time` and `backlog-files`.

#![cfg(unix)]

mod common;

use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{Fixture, lines};
use rustix::process::{Pid, Signal, kill_process};

#[test]
fn agent_help_is_one_page_with_the_commands_and_the_json_shape() {
    let done = Fixture::empty().run(&["agent-help"]);
    assert_eq!(done.status.code(), Some(0));
    let page = lines(&done.stdout);
    assert!(page.len() < 150, "{}", page.len());
    let text = page.join("\n");
    for word in [
        "check",
        "budget",
        "time",
        "backlog-files",
        "placement",
        "offline",
        "prepare",
        "--json",
        "schema_version",
        "124",
    ] {
        assert!(text.contains(word), "{word}");
    }
}

#[test]
fn budget_reads_the_file_over_the_defaults() {
    let repo = Fixture::empty();
    let out = |args: &[&str]| lines(&repo.run(args).stdout);
    assert_eq!(out(&["budget", "commit"]), ["15"]);
    assert_eq!(out(&["budget", "T2"]), ["180"]);
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[budgets]\ncommit = 9.5\n[[override]]\ntier = \"landing\"\nlimit = 600\nreason = \"r\"\n",
    );
    assert_eq!(out(&["budget", "commit"]), ["9.5"]);
    assert_eq!(
        out(&["budget", "landing", "--json"]),
        [
            r#"{"schema_version":1,"seconds":600.0,"source":"dev-flow.toml [[override]]","tier":"landing"}"#
        ]
    );
    repo.write("dev-flow.toml", "kind = \"tool\"\n[budgets]\ncommit = 20\n");
    let done = repo.run(&["budget", "commit"]);
    assert_eq!(done.status.code(), Some(1));
    assert!(lines(&done.stderr)[0].contains("looser than the shared 15 s"));
    assert_eq!(repo.run(&["budget", "T1"]).status.code(), Some(2));
}

#[test]
fn time_passes_the_exit_code_through() {
    let repo = Fixture::empty();
    let done = repo.run(&[
        "time",
        "--tier",
        "commit",
        "--",
        "sh",
        "-c",
        "echo hi; exit 3",
    ]);
    assert_eq!(done.status.code(), Some(3));
    assert_eq!(lines(&done.stdout), ["hi"]);
    let done = repo.run(&[
        "time",
        "--tier",
        "commit",
        "--",
        "sh",
        "-c",
        "kill -TERM $$",
    ]);
    assert_eq!(done.status.code(), Some(143));
    let done = repo.run(&["time", "--tier", "commit", "--", "./not-there"]);
    assert_eq!(done.status.code(), Some(127));
}

#[test]
fn time_stops_the_group_over_twice_the_limit() {
    let repo = Fixture::empty();
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[budgets]\ncommit = 0.3\n",
    );
    let started = Instant::now();
    // The grandchild ignores INT and TERM and keeps the output pipe open: only a stopped group ends the read.
    let script = "sh -c 'trap \"\" INT TERM; sleep 30; echo late' & wait";
    let done = repo
        .command(&["time", "--tier", "commit", "--", "sh", "-c", script])
        .env("TIERLINE_GRACE", "0.2")
        .output()
        .unwrap();
    assert_eq!(done.status.code(), Some(124));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(lines(&done.stdout), Vec::<String>::new());
    let said = lines(&done.stderr);
    assert!(
        said.iter()
            .any(|line| line.starts_with("stopped: over twice the commit time limit of 0.3 s")),
        "{said:#?}"
    );
}

#[test]
fn time_stops_a_descendant_that_left_the_group() {
    // `setsid` is a Linux command
    if !cfg!(target_os = "linux") {
        return;
    }
    let repo = Fixture::empty();
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[budgets]\ncommit = 0.3\n",
    );
    let started = Instant::now();
    // it keeps the output pipe open: the read ends only when it is dead
    let script = "setsid sleep 30 & wait";
    let done = repo
        .command(&["time", "--tier", "commit", "--", "sh", "-c", script])
        .env("TIERLINE_GRACE", "0.2")
        .output()
        .unwrap();
    assert_eq!(done.status.code(), Some(124));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn the_command_runs_in_a_session_of_its_own() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let repo = Fixture::empty();
    // with a session of its own it has no terminal to wait on; field 6 of `stat` is the session
    let script =
        "read -r pid comm state parent group session rest < /proc/$$/stat; [ \"$session\" = $$ ]";
    let done = repo.run(&["time", "--tier", "commit", "--", "sh", "-c", script]);
    assert_eq!(done.status.code(), Some(0));
}

#[test]
fn a_signal_ignored_at_start_stays_ignored_in_the_command() {
    let repo = Fixture::empty();
    let own = env!("CARGO_BIN_EXE_tierline");
    for signal in ["HUP", "INT", "TERM"] {
        let script = format!(
            "trap '' {signal}; exec '{own}' time --tier commit -- sh -c 'kill -s {signal} $$; echo alive'"
        );
        let done = Command::new("sh")
            .args(["-c", &script])
            .current_dir(repo.root())
            .output()
            .unwrap();
        assert_eq!(lines(&done.stdout), ["alive"], "{signal}: {done:?}");
        assert_eq!(done.status.code(), Some(0));
    }
}

#[test]
fn a_signal_to_time_reaches_the_command() {
    let repo = Fixture::empty();
    for (signal, code) in [(Signal::HUP, 11), (Signal::INT, 12), (Signal::TERM, 13)] {
        // without forwarding the sleep ends first and the code is 0
        let script = "trap 'exit 11' HUP; trap 'exit 12' INT; trap 'exit 13' TERM; echo ready; \
                      sleep 5 >/dev/null & wait $!; exit 0";
        let mut child = repo
            .command(&["time", "--tier", "commit", "--", "sh", "-c", script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut said)
            .unwrap();
        assert_eq!(said, "ready\n");
        kill_process(Pid::from_child(&child), signal).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(code));
    }
}

#[test]
fn time_warns_over_the_limit() {
    let repo = Fixture::empty();
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[budgets]\ncommit = 0.8\n",
    );
    let done = repo.run(&["time", "--tier", "commit", "--", "sleep", "1"]);
    assert_eq!(done.status.code(), Some(0));
    assert!(lines(&done.stderr)[0].starts_with("warning: over the commit time limit of 0.8 s"));
}

/// A repo with a commit limit, `load-fair` as given.
fn limited_repo(limit: &str, load_fair: bool) -> Fixture {
    let repo = Fixture::empty();
    repo.write(
        "dev-flow.toml",
        &format!("kind = \"tool\"\nload-fair = {load_fair}\n[budgets]\ncommit = {limit}\n"),
    );
    repo
}

/// `time` of `script` with a fake `"<load> <cpus>"` reading: the exit code, the wall time and stderr as one text.
fn under_load(repo: &Fixture, load: &str, script: &str) -> (Option<i32>, Duration, String) {
    let started = Instant::now();
    let done = repo.run_with(
        &["time", "--tier", "commit", "--", "sh", "-c", script],
        &[("TIERLINE_LOAD", load), ("TIERLINE_GRACE", "0.2")],
    );
    (
        done.status.code(),
        started.elapsed(),
        lines(&done.stderr).join("\n"),
    )
}

#[test]
fn without_load_fair_the_load_changes_nothing() {
    let (code, took, said) = under_load(&limited_repo("0.3", false), "1000 1", "sleep 30");
    assert_eq!(code, Some(124), "{said}");
    assert!(took < Duration::from_secs(10), "{took:?}");
    assert!(said.contains("s counted)"), "{said}");
    assert!(!said.contains("fair"), "{said}");
}

#[test]
fn load_fair_counts_a_wall_second_by_the_load() {
    let repo = limited_repo("0.6", true);
    // at most one load per CPU: wall seconds, so twice the limit stops it
    let (code, _, said) = under_load(&repo, "4 4", "sleep 30");
    assert_eq!(code, Some(124), "{said}");
    assert!(said.contains("s wall, "), "{said}");
    // (4 / 5.66)^2 = 0.5: over the limit, under twice it
    let (code, _, said) = under_load(&repo, "5.66 4", "sleep 1.5");
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.starts_with("warning: over the commit time limit of 0.6 s ("),
        "{said}"
    );
    assert!(said.contains("s wall, "), "{said}");
    assert!(said.ends_with("s fair counted)"), "{said}");
    // (4 / 8)^2 = 0.25: within the limit although the wall time is over it
    let (code, _, said) = under_load(&repo, "8 4", "sleep 1.5");
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.starts_with("note: within the commit time limit"),
        "{said}"
    );
}

#[test]
fn a_stuck_run_is_stopped_at_eight_limits_of_wall_time() {
    // without the floor a second would count for a millionth
    let (code, took, said) = under_load(&limited_repo("0.3", true), "1000 1", "sleep 30; true");
    assert_eq!(code, Some(124), "{said}");
    assert!(took >= Duration::from_millis(2400), "{took:?}");
    assert!(took < Duration::from_secs(10), "{took:?}");
    assert!(said.contains("s fair counted)"), "{said}");
}

#[test]
fn a_stop_names_the_slowest_step_and_what_to_do_with_a_pass() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let (code, _, said) = under_load(&limited_repo("0.8", true), "1 4", "sleep 30; true");
    assert_eq!(code, Some(124), "{said}");
    assert!(said.contains("slowest step: sleep 30 ("), "{said}");
    assert!(
        said.contains("carry the PASS record: re-ship without rerunning the gate"),
        "{said}"
    );
}

#[test]
fn an_unreadable_load_counts_wall_seconds_and_says_so() {
    let (code, _, said) = under_load(&limited_repo("0.3", true), "none", "sleep 30");
    assert_eq!(code, Some(124), "{said}");
    assert!(
        said.contains("load unknown: wall seconds counted"),
        "{said}"
    );
}

#[test]
fn backlog_files_fail_when_listed_or_staged() {
    let repo = Fixture::empty();
    assert_eq!(
        repo.run(&["backlog-files", "README.md"]).status.code(),
        Some(0)
    );
    let done = repo.run(&["backlog-files", "docs/backlog/B-1-a.md"]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        lines(&done.stdout)[0],
        "no-backlog-files: docs/backlog/B-1-a.md: items of this repo live in the backlog hub, not in files"
    );
    repo.write("docs/backlog/B-2-b.md", "x\n");
    repo.git(&["add", "-A"]);
    assert_eq!(
        repo.run(&["backlog-files", "--staged"]).status.code(),
        Some(1)
    );
    repo.commit("add", "2030-01-01T00:00:00Z");
    repo.git(&["rm", "-q", "docs/backlog/B-2-b.md"]);
    assert_eq!(
        repo.run(&["backlog-files", "--staged"]).status.code(),
        Some(0)
    );
}

#[test]
fn placement_offline_and_prepare_read_the_file() {
    let repo = Fixture::empty();
    let out = |args: &[&str]| lines(&repo.run(args).stdout);
    assert_eq!(out(&["offline"]), ["false"]);
    assert_eq!(out(&["prepare"]), Vec::<String>::new());
    assert_eq!(out(&["placement"]), Vec::<String>::new());
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\noffline = true\nprepare = [\"just a\", \"b --c\"]\n\
         [placement.lint]\nscope = \"all\"\nneeds-merged-tree = true\n[placement.\"x y\"]\ncacheable-by = \"tree\"\n",
    );
    assert_eq!(out(&["offline"]), ["true"]);
    assert_eq!(
        out(&["offline", "--json"]),
        [r#"{"offline":true,"schema_version":1}"#]
    );
    assert_eq!(out(&["prepare"]), ["just a", "b --c"]);
    assert_eq!(
        out(&["prepare", "--json"]),
        [r#"{"prepare":["just a","b --c"],"schema_version":1}"#]
    );
    assert_eq!(
        out(&["placement"]),
        [
            "lint needs-merged-tree=true scope=all",
            "x y cacheable-by=tree"
        ]
    );
    assert_eq!(
        out(&["placement", "--json"]),
        [
            r#"{"placement":{"lint":{"needs-merged-tree":true,"scope":"all"},"x y":{"cacheable-by":"tree"}},"schema_version":1}"#
        ]
    );
}

#[test]
fn a_refused_file_is_one_line_and_exit_1() {
    let repo = Fixture::empty();
    repo.write("dev-flow.toml", "kind = \"tool\"\noffline = 1\n");
    for command in ["placement", "offline", "prepare"] {
        let done = repo.run(&[command]);
        assert_eq!(done.status.code(), Some(1), "{command}");
        let err = lines(&done.stderr);
        assert_eq!(err.len(), 1, "{command}");
        assert!(
            err[0].contains("dev-flow.toml: offline must be true or false"),
            "{command}"
        );
    }
}
