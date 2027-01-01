//! `run` on a real git repo, with a fake `prek` that passes, fails or hangs by the hook id.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::Fixture;
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};

/// The last word of a call is the hook id: a `red*` fails, `slow` outlasts every limit, a `nap*` takes 4 s,
/// a `meet*` passes only once three `meet*` have started (it gives up after 30 s), the rest pass.
const PREK: &str = r#"#!/bin/sh
for id; do :; done
echo "$id" >>"$CALLS"
case $id in
red*) echo "boom $id"; exit 1 ;;
slow) sleep 20 ;;
nap*) sleep 4 ;;
format)
    if ! grep -q formatted code.txt; then
        echo formatted >code.txt
        exit 1
    fi
    ;;
check-formatted)
    grep -q formatted code.txt || { echo "not formatted"; exit 1; }
    ;;
raw) ! grep -qs formatted code.txt || exit 1 ;;
lint)
    echo formatted >code.txt
    echo "boom lint"
    exit 1
    ;;
churn)
    echo again >>code.txt
    exit 1
    ;;
held-format)
    # rewrites only once the test holds the lock that the run will ask for again
    : >"$CALLS.up"
    until [ -e "$CALLS.held" ]; do sleep 0.1; done
    if ! grep -q formatted code.txt; then
        echo formatted >code.txt
        exit 1
    fi
    ;;
restless)
    echo again >>code.txt
    [ "$(grep -c . code.txt)" -gt 1 ]
    ;;
here) test -f here/x || exit 1 ;;
parting)
    # INT is what a stopped run gets first
    trap 'printf "parting words"; exit 1' INT TERM
    : >"$CALLS.up"
    sleep 20 &
    wait
    ;;
trip)
    until [ -e "$CALLS.up" ]; do sleep 0.1; done
    exit 1
    ;;
meet*)
    : >"$CALLS.$id"
    tries=0
    until [ "$(ls "$CALLS".meet* | wc -l)" -eq 3 ]; do
        tries=$((tries + 1))
        [ "$tries" -lt 300 ] || exit 1
        sleep 0.1
    done
    ;;
esac
"#;

fn config(ids: &[&str]) -> String {
    let mut hooks = String::new();
    for id in ids {
        for line in ["    -   id: ", id, "\n        files: ^", id, "/\n"] {
            hooks.push_str(line);
        }
    }
    format!("repos:\n-   repo: local\n    hooks:\n{hooks}")
}

struct Repo {
    repo: Fixture,
}

impl Repo {
    fn new(ids: &[&str], flow: &str) -> Self {
        let repo = Fixture::empty();
        repo.git(&["config", "user.name", "t"]);
        repo.git(&["config", "user.email", "t@t"]);
        repo.write(".pre-commit-config.yaml", &config(ids));
        repo.write("dev-flow.toml", &format!("kind = \"tool\"\n{flow}"));
        // a file for each hook: one that no file matches runs nothing
        for id in ids {
            repo.write(&format!("{id}/x"), "x\n");
        }
        repo.commit("base", "2030-01-01T00:00:00Z");
        let bin = repo.root().parent().unwrap().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("prek"), PREK).unwrap();
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(bin.join("prek"), mode).unwrap();
        Self { repo }
    }

    /// The folder around the checkout: what is written there does not dirty the tree.
    fn outside(&self) -> PathBuf {
        self.repo.root().parent().unwrap().to_path_buf()
    }

    fn run(&self, more: &[&str]) -> Output {
        self.run_tier("landing", more)
    }

    fn run_tier(&self, tier: &str, more: &[&str]) -> Output {
        self.command(tier, more).output().unwrap()
    }

    fn command(&self, tier: &str, more: &[&str]) -> Command {
        let outside = self.outside();
        let home = outside.display().to_string();
        let path = format!(
            "{}:{}",
            outside.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let calls = outside.join("calls").display().to_string();
        let args = [&["run", "--tier", tier], more].concat();
        let mut command = self.repo.command(&args);
        command.envs([
            ("HOME", home.as_str()),
            ("XDG_CONFIG_HOME", &home),
            ("PATH", &path),
            ("CALLS", &calls),
            ("TIERLINE_GRACE", "0.2"),
            ("SKIP", ""),
            ("PREK_SKIP", ""),
        ]);
        command
    }

    /// The commits that have a note.
    fn noted(&self) -> String {
        self.repo
            .git_out(&["notes", "--ref=refs/notes/tierline", "list"])
    }

    /// The hook ids the fake `prek` was called with, since the last look.
    fn calls(&self) -> Vec<String> {
        let path = self.outside().join("calls");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _none_yet = std::fs::remove_file(path);
        text.lines().map(str::to_owned).collect()
    }

    fn note(&self) -> Value {
        let note = self
            .repo
            .git_out(&["notes", "--ref=refs/notes/tierline", "show", "HEAD"]);
        serde_json::from_str(note.lines().last().unwrap()).unwrap()
    }
}

fn code(done: &Output) -> i32 {
    done.status.code().unwrap()
}

/// `id:result` of every hook of a record.
fn results(record: &Value) -> Vec<String> {
    record["hooks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hook| {
            format!(
                "{}:{}",
                hook["id"].as_str().unwrap(),
                hook["result"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn a_pass_runs_each_hook_once_records_them_and_is_carried() {
    let repo = Repo::new(&["a", "b"], "");
    let done = repo.run(&[]);
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(repo.calls(), ["a", "b"]);
    let record = repo.note();
    assert_eq!(record["result"], "pass");
    assert_eq!(record["deferred"], json!([]));
    assert_eq!(results(&record), ["a:pass", "b:pass"]);

    let again = repo.run(&[]);
    assert_eq!(code(&again), 0, "{again:?}");
    assert!(String::from_utf8_lossy(&again.stdout).contains("carried"));
    assert_eq!(repo.calls(), Vec::<String>::new());
    assert_eq!(code(&repo.run(&["--no-carry"])), 0);
    assert_eq!(repo.calls(), ["a", "b"]);
}

#[test]
fn the_first_red_stops_the_run_and_keep_going_lists_every_failure() {
    let repo = Repo::new(&["a", "red1", "b", "red2"], "");
    let done = repo.run(&[]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert_eq!(repo.calls(), ["a", "red1"]);
    assert_eq!(
        results(&repo.note()),
        ["a:pass", "red1:fail", "b:skipped", "red2:skipped"]
    );

    let done = repo.run(&["--keep-going", "--order", "config"]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert_eq!(repo.calls(), ["a", "red1", "b", "red2"]);
    let out = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(out.contains("failed: red1, red2"), "{out}");
    assert_eq!(repo.note()["result"], "fail");
}

#[test]
fn hooks_run_in_the_named_checkout_not_in_the_callers_folder() {
    let repo = Repo::new(&["here"], "");
    let outside = repo.outside();
    let path = format!(
        "{}:{}",
        outside.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let done = repo
        .repo
        .command(&["run", "--tier", "landing"])
        .arg(repo.repo.root())
        .current_dir(&outside)
        .env("PATH", path)
        .env("CALLS", outside.join("calls"))
        .env("SKIP", "")
        .env("PREK_SKIP", "")
        .output()
        .unwrap();
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(results(&repo.note()), ["here:pass"]);
}

#[test]
fn a_tier_given_by_its_short_name_has_its_time_limit() {
    let repo = Repo::new(&["slow"], "[budgets]\nnightly = 1\n");
    let done = repo.run_tier("T4", &[]);
    assert_eq!(code(&done), 3, "{done:?}");
}

#[test]
fn a_run_over_twice_the_limit_is_stopped_and_recorded_as_a_failure() {
    let repo = Repo::new(&["a", "slow", "b"], "[budgets]\nlanding = 1\n");
    let file = repo.outside().join("result.json");
    let done = repo.run(&["--keep-going", "--result", &file.display().to_string()]);
    assert_eq!(code(&done), 3, "{done:?}");
    assert_eq!(repo.calls(), ["a", "slow"]);
    assert_eq!(results(&repo.note()), ["a:pass", "slow:fail", "b:skipped"]);
    let result: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(result["result"], "stopped");
    assert_eq!(result["recorded"], true);
}

#[test]
fn a_base_defers_what_the_changes_do_not_need_and_a_dry_run_runs_nothing() {
    let repo = Repo::new(&["a", "b"], "");
    repo.repo.git(&["checkout", "-qb", "work"]);
    repo.repo.write("b/x", "changed\n");
    repo.repo.commit("work", "2030-01-02T00:00:00Z");

    let plan = repo.run(&["--base", "main", "--dry-run"]);
    assert_eq!(code(&plan), 0, "{plan:?}");
    let plan: Value = serde_json::from_slice(&plan.stdout).unwrap();
    assert_eq!(plan["steps"].as_array().unwrap().len(), 1);
    assert_eq!(plan["steps"][0]["hook"], "b");
    assert_eq!(plan["deferred"], json!(["a"]));
    assert_eq!(repo.calls(), Vec::<String>::new());

    assert_eq!(code(&repo.run(&["--base", "main"])), 0);
    assert_eq!(repo.calls(), ["b"]);
    assert_eq!(repo.note()["deferred"], json!(["a"]));
    // a selective pass does not carry: the next full run runs everything
    assert_eq!(code(&repo.run(&[])), 0);
    assert_eq!(repo.calls(), ["a", "b"]);
}

#[test]
fn a_narrowed_hook_gets_its_packages_and_its_pass_is_not_carried_as_full() {
    let repo = Repo::new(&["a"], "[select.narrow]\ncargo = [\"a\"]\n");
    let prek = "#!/bin/sh\necho \"got:$TIERLINE_PACKAGES\" >>\"$CALLS\"\n";
    std::fs::write(repo.outside().join("bin").join("prek"), prek).unwrap();
    repo.repo
        .write("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n");
    repo.repo.write("a/Cargo.toml", "[package]\nname = \"a\"\n");
    repo.repo.write("b/Cargo.toml", "[package]\nname = \"b\"\n");
    repo.repo.commit("workspace", "2030-01-02T00:00:00Z");
    repo.repo.git(&["checkout", "-qb", "work"]);
    repo.repo.write("a/x.rs", "x\n");
    repo.repo.commit("work", "2030-01-03T00:00:00Z");

    assert_eq!(code(&repo.run(&["--base", "main"])), 0);
    assert_eq!(repo.calls(), ["got:--package a"]);
    assert_eq!(repo.note()["deferred"], json!(["a"]));
    assert_eq!(code(&repo.run(&[])), 0);
    assert_eq!(repo.calls(), ["got:"]);
}

#[test]
fn changes_in_the_work_tree_are_run_and_not_recorded_and_a_skip_variable_is_refused() {
    let repo = Repo::new(&["a"], "");
    repo.repo.write("loose.txt", "x\n");
    let done = repo.run(&[]);
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(repo.calls(), ["a"]);
    assert!(String::from_utf8_lossy(&done.stderr).contains("not recorded"));
    let notes = repo.repo.git_out(&["for-each-ref", "refs/notes/"]);
    assert_eq!(notes, "");

    let outside = repo.outside().display().to_string();
    let refused = repo.repo.run_with(
        &["run", "--tier", "landing"],
        &[("HOME", &outside), ("SKIP", "a")],
    );
    assert_eq!(code(&refused), 2, "{refused:?}");
}

/// Write one record on HEAD that says how each hook went.
fn seed(repo: &Repo, hooks: &[(&str, &str, f64)]) {
    let file = repo.outside().join("hooks.jsonl");
    let lines: Vec<String> = hooks
        .iter()
        .map(|&(id, result, s)| json!({"id": id, "result": result, "s": s}).to_string())
        .collect();
    std::fs::write(&file, lines.join("\n")).unwrap();
    let file = file.display().to_string();
    let added = repo.repo.run(&[
        "record", "add", "--tier", "landing", "--result", "pass", "--hooks", &file,
    ]);
    assert_eq!(code(&added), 0, "{added:?}");
}

#[test]
fn what_failed_last_runs_first_and_stops_the_run_before_the_slow_hook() {
    let repo = Repo::new(&["nap", "red"], "");
    seed(&repo, &[("nap", "pass", 4.0), ("red", "fail", 0.1)]);
    let started = Instant::now();
    let done = repo.run(&["--no-carry"]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert!(
        started.elapsed().as_secs_f64() < 3.0,
        "{:?}",
        started.elapsed()
    );
    assert_eq!(repo.calls(), ["red"]);
    assert_eq!(results(&repo.note()), ["red:fail", "nap:skipped"]);
}

#[test]
fn three_shards_run_side_by_side() {
    let repo = Repo::new(&["meet1", "meet2", "meet3"], "");
    let seeded = [
        ("meet1", "pass", 4.0),
        ("meet2", "pass", 4.0),
        ("meet3", "pass", 4.0),
    ];
    seed(&repo, &seeded);
    // each hook passes only while the other two run, so a pass proves the overlap without a clock
    let done = repo.run(&["--no-carry", "--shards", "3"]);
    assert_eq!(code(&done), 0, "{done:?}");
    let mut calls = repo.calls();
    calls.sort();
    assert_eq!(calls, ["meet1", "meet2", "meet3"]);
    assert_eq!(repo.note()["result"], "pass");
}

#[test]
fn the_first_red_of_a_shard_stops_the_others_and_its_output_is_prefixed_and_logged() {
    let repo = Repo::new(&["slow", "red"], "");
    seed(&repo, &[("slow", "pass", 20.0), ("red", "pass", 0.1)]);
    let started = Instant::now();
    let done = repo.run(&["--no-carry", "--shards", "2"]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert!(
        started.elapsed().as_secs_f64() < 10.0,
        "{:?}",
        started.elapsed()
    );
    let out = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(out.contains("] boom red"), "{out}");
    let mut found = results(&repo.note());
    found.sort();
    assert_eq!(found, ["red:fail", "slow:skipped"]);
    let log = repo
        .repo
        .root()
        .join(".git/tierline/run/pre-commit-red.log");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "boom red\n");
}

/// The `parting` hook wrote its last words to its log, and they were shown, though the line has no end.
fn parting_words_are_shown(repo: &Repo, done: &Output) {
    let log = repo
        .repo
        .root()
        .join(".git/tierline/run/pre-commit-parting.log");
    let logged = std::fs::read_to_string(log).unwrap();
    assert!(logged.contains("parting words"), "{logged}");
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(out.contains("] parting words"), "{out}");
}

#[test]
fn the_last_output_of_a_cancelled_shard_is_shown() {
    let repo = Repo::new(&["parting", "trip"], "");
    seed(&repo, &[("parting", "pass", 20.0), ("trip", "pass", 0.1)]);
    let done = repo.run(&["--no-carry", "--shards", "2"]);
    assert_eq!(code(&done), 1, "{done:?}");
    parting_words_are_shown(&repo, &done);
}

#[test]
fn the_last_output_of_a_shard_over_its_time_limit_is_shown() {
    let repo = Repo::new(&["parting", "a"], "[budgets]\nlanding = 1\n");
    seed(&repo, &[("parting", "pass", 20.0), ("a", "pass", 0.1)]);
    let done = repo.run(&["--no-carry", "--shards", "2"]);
    assert_eq!(code(&done), 3, "{done:?}");
    parting_words_are_shown(&repo, &done);
}

#[test]
fn a_lock_group_stays_in_one_shard() {
    let flow = "[run.locks]\ncargo = [\"a\", \"c\"]\n";
    let repo = Repo::new(&["a", "b", "c"], flow);
    seed(
        &repo,
        &[("a", "pass", 3.0), ("b", "pass", 3.0), ("c", "pass", 3.0)],
    );
    let plan = repo.run(&["--no-carry", "--shards", "3", "--dry-run"]);
    assert_eq!(code(&plan), 0, "{plan:?}");
    let plan: Value = serde_json::from_slice(&plan.stdout).unwrap();
    let shards: Vec<Value> = plan["shards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|shard| shard["hooks"].clone())
        .collect();
    assert_eq!(shards, [json!(["a", "c"]), json!(["b"])]);
    assert_eq!(repo.calls(), Vec::<String>::new());
}

#[test]
fn a_named_lock_makes_a_run_in_another_worktree_wait_and_say_who_holds_it() {
    let repo = Repo::new(&["nap"], "[run.locks]\ne2e = [\"nap\"]\n");
    let other = repo.outside().join("other");
    let other = other.to_str().unwrap();
    repo.repo.git(&["worktree", "add", "-q", "--detach", other]);
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| repo.run(&[]));
        let started = Instant::now();
        // the first run holds the lock once its hook was called
        while !repo.outside().join("calls").exists() {
            assert!(started.elapsed().as_secs() < 30, "the first run never ran");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let result = repo.outside().join("result.json");
        let second = repo.run(&["--no-carry", "--result", result.to_str().unwrap(), other]);
        (first.join().unwrap(), second)
    });
    assert_eq!((code(&first), code(&second)), (0, 0));
    let said = String::from_utf8_lossy(&second.stderr).into_owned();
    assert!(said.contains("lock e2e: waiting, held by pid "), "{said}");
    assert!(said.contains("(tier landing, nap)"), "{said}");
    assert!(said.contains("lock e2e: taken"), "{said}");
    let result = std::fs::read_to_string(repo.outside().join("result.json")).unwrap();
    let result: Value = serde_json::from_str(&result).unwrap();
    // the wait, about as long as the hook, is not counted
    assert!(result["run_s"].as_f64().unwrap() < 7.0, "{result}");
}

#[test]
fn a_fixer_passes_with_fix_and_an_error_it_cannot_fix_still_fails() {
    let repo = Repo::new(&["format", "lint"], "");
    repo.repo.write("code.txt", "raw\n");
    repo.repo.commit("code", "2030-01-02T00:00:00Z");
    let result = repo.outside().join("result.json");
    let done = repo.run(&[
        "--fix",
        "--keep-going",
        "--order",
        "config",
        "--result",
        result.to_str().unwrap(),
    ]);
    assert_eq!(code(&done), 1, "{done:?}");
    // the fixer runs twice and passes; the linter changes nothing the second time round and runs once
    assert_eq!(repo.calls(), ["format", "format", "lint"]);
    let summary: Value = serde_json::from_str(&std::fs::read_to_string(result).unwrap()).unwrap();
    assert_eq!(results(&summary), ["format:pass", "lint:fail"]);
    assert_eq!(summary["fixed"], json!(["code.txt"]));
    assert_eq!(summary["recorded"], json!(false));
}

#[test]
fn a_fixed_pass_reruns_what_saw_older_files_and_is_recorded_for_the_new_tree() {
    let repo = Repo::new(&["a", "format"], "");
    repo.repo.write("code.txt", "raw\n");
    repo.repo.commit("code", "2030-01-02T00:00:00Z");
    let done = repo.run(&["--fix", "--order", "config"]);
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(repo.calls(), ["a", "format", "format", "a"]);
    repo.repo.commit("fixed", "2030-01-03T00:00:00Z");
    let done = repo.run(&[]);
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(repo.calls(), Vec::<String>::new(), "{done:?}");
}

#[test]
fn a_hook_that_fails_on_the_rewritten_files_fails_the_run() {
    let repo = Repo::new(&["raw", "format"], "");
    repo.repo.write("code.txt", "raw\n");
    repo.repo.commit("code", "2030-01-02T00:00:00Z");
    let result = repo.outside().join("result.json");
    let file = result.to_str().unwrap();
    let done = repo.run(&["--fix", "--order", "config", "--result", file]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert_eq!(repo.calls(), ["raw", "format", "format", "raw"]);
    let summary: Value = serde_json::from_str(&std::fs::read_to_string(result).unwrap()).unwrap();
    assert_eq!(results(&summary), ["raw:fail", "format:pass"]);
    assert_eq!(summary["result"], "fail");
}

#[test]
fn a_fixer_fails_without_fix_and_when_it_never_settles() {
    let repo = Repo::new(&["format"], "");
    repo.repo.write("code.txt", "raw\n");
    repo.repo.commit("code", "2030-01-02T00:00:00Z");
    assert_eq!(code(&repo.run(&[])), 1);
    assert_eq!(repo.calls(), ["format"]);
    // `restless` exits 0 the second time, `churn` never does
    for id in ["churn", "restless"] {
        let repo = Repo::new(&[id], "");
        let done = repo.run(&["--fix"]);
        assert_eq!(code(&done), 1, "{done:?}");
        assert_eq!(repo.calls(), [id, id]);
        assert!(
            String::from_utf8_lossy(&done.stdout).contains("fixed: code.txt"),
            "{done:?}"
        );
    }
}

#[test]
fn declared_fix_commands_run_before_tier_checks() {
    let repo = Repo::new(
        &["check-formatted"],
        "[fix]\nT0 = [\"echo formatted >code.txt\"]\n",
    );
    repo.repo.write("code.txt", "raw\n");
    repo.repo.commit("code", "2030-01-02T00:00:00Z");
    let result = repo.outside().join("result.json");
    let done = repo.run_tier("T0", &["--fix", "--result", result.to_str().unwrap()]);
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(repo.calls(), ["check-formatted"]);
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(out.contains("fix: echo formatted >code.txt"), "{out}");
    assert!(out.contains("fixed: code.txt"), "{out}");
    let summary: Value = serde_json::from_str(&std::fs::read_to_string(result).unwrap()).unwrap();
    assert_eq!(summary["tier"], "commit");
    assert_eq!(summary["result"], "pass");
    assert_eq!(summary["fixed"], json!(["code.txt"]));
}

#[test]
fn fix_with_no_declared_commands_succeeds_cleanly_and_runs_checks() {
    let repo = Repo::new(&["a"], "");
    let done = repo.run(&["--fix"]);
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(repo.calls(), ["a"]);
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(
        out.contains("fix: no fix commands declared for landing"),
        "{out}"
    );
}

#[test]
fn failing_declared_fix_command_reports_clearly() {
    let repo = Repo::new(&["a"], "[fix]\nlanding = [\"echo bad fix >&2; exit 2\"]\n");
    let done = repo.run(&["--fix"]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert_eq!(repo.calls(), Vec::<String>::new(), "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(
        err.contains("fix command failed (exit 2): echo bad fix >&2; exit 2: bad fix"),
        "{err}"
    );
}

#[test]
fn a_declared_fix_command_over_the_limit_is_stopped_and_named() {
    let repo = Repo::new(
        &["a"],
        "[budgets]\nlanding = 1\n[fix]\nlanding = [\"sleep 20\"]\n",
    );
    let done = repo.run(&["--fix"]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert_eq!(repo.calls(), Vec::<String>::new(), "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(
        err.contains("fix command failed (timed out): sleep 20"),
        "{err}"
    );
}

#[test]
fn a_hooks_log_that_cannot_be_written_is_refused_with_its_path() {
    let repo = Repo::new(&["a"], "");
    let log = repo.outside().join("nowhere").join("hooks.log");
    let done = repo.run(&["--hooks-log", &log.display().to_string()]);
    assert_eq!(code(&done), 2, "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(err.contains(&format!("{}: ", log.display())), "{err}");
}

/// What a run that ran no hook looks like: no pass, no record.
fn ran_nothing(repo: &Repo, done: &Output) {
    assert_eq!(code(done), 1, "{done:?}");
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(out.contains("nothing ran, not a pass"), "{out}");
    let check = repo
        .repo
        .run(&["record", "check", "HEAD", "--tier", "landing"]);
    assert_eq!(code(&check), 1, "{check:?}");
}

#[test]
fn a_run_whose_hooks_are_all_manual_is_not_a_pass() {
    let repo = Repo::new(&[], "");
    repo.repo.write(
        ".pre-commit-config.yaml",
        "repos:\n-   repo: local\n    hooks:\n    -   id: a\n        stages: [manual]\n",
    );
    repo.repo.commit("manual", "2030-01-02T00:00:00Z");
    ran_nothing(&repo, &repo.run(&[]));
}

#[test]
fn a_run_whose_hooks_match_no_file_is_not_a_pass() {
    let repo = Repo::new(&["a"], "");
    repo.repo
        .write(".pre-commit-config.yaml", &config(&["none"]));
    repo.repo.commit("idle", "2030-01-02T00:00:00Z");
    ran_nothing(&repo, &repo.run(&[]));
}

#[test]
fn a_run_of_a_hook_whose_types_match_no_file_is_not_a_pass() {
    let repo = Repo::new(&[], "");
    repo.repo.write(
        ".pre-commit-config.yaml",
        "repos:\n-   repo: local\n    hooks:\n    -   id: a\n        types: [python]\n",
    );
    repo.repo.commit("types", "2030-01-02T00:00:00Z");
    ran_nothing(&repo, &repo.run(&[]));
}

#[test]
fn a_base_whose_changes_need_no_hook_passes_and_records_nothing() {
    let repo = Repo::new(&["a", "b"], "");
    repo.repo.git(&["checkout", "-qb", "work"]);
    repo.repo.write("docs/x.md", "x\n");
    repo.repo.commit("docs", "2030-01-02T00:00:00Z");
    let file = repo.outside().join("result.json");
    let done = repo.run(&["--base", "main", "--result", &file.display().to_string()]);
    assert_eq!(code(&done), 0, "{done:?}");
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(
        out.contains("nothing selected, 2 hooks deferred, not recorded"),
        "{out}"
    );
    assert_eq!(repo.calls(), Vec::<String>::new());
    let result: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(result["result"], "nothing");
    assert_eq!(result["recorded"], false);
    let check = repo.repo.run(&[
        "record",
        "check",
        "HEAD",
        "--tier",
        "landing",
        "--allow-deferred",
    ]);
    assert_eq!(code(&check), 1, "{check:?}");
}

#[test]
fn a_base_whose_selected_hooks_find_no_file_is_not_a_pass() {
    let repo = Repo::new(&["a"], "");
    repo.repo.git(&["checkout", "-qb", "work"]);
    repo.repo.git(&["rm", "-q", "a/x"]);
    repo.repo.commit("gone", "2030-01-02T00:00:00Z");
    ran_nothing(&repo, &repo.run(&["--base", "main"]));
}

#[test]
fn a_hook_that_matches_no_file_is_recorded_as_skipped_beside_one_that_ran() {
    let repo = Repo::new(&["a"], "");
    repo.repo
        .write(".pre-commit-config.yaml", &config(&["a", "none"]));
    repo.repo.commit("idle", "2030-01-02T00:00:00Z");
    let done = repo.run(&["--order", "config"]);
    assert_eq!(code(&done), 0, "{done:?}");
    let record = repo.note();
    assert_eq!(record["ran"], 1);
    assert_eq!(results(&record), ["a:pass", "none:skipped"]);
}

#[test]
fn a_file_that_a_fix_command_makes_is_checked_by_its_hook() {
    let repo = Repo::new(
        &["a"],
        "[fix]\nlanding = [\"mkdir -p made && echo x >made/x\"]\n",
    );
    repo.repo
        .write(".pre-commit-config.yaml", &config(&["a", "made"]));
    repo.repo
        .commit("a hook for what is made", "2030-01-02T00:00:00Z");
    let done = repo.run(&["--fix"]);
    assert_eq!(code(&done), 0, "{done:?}");
    assert_eq!(repo.calls(), ["a", "made"]);
    assert_eq!(results(&repo.note()), ["a:pass", "made:pass"]);
}

#[test]
fn a_run_of_the_manual_stage_is_not_carried_by_a_gate_pass() {
    let repo = Repo::new(&["a"], "");
    repo.repo.write(
        ".pre-commit-config.yaml",
        "repos:\n-   repo: local\n    hooks:\n    -   id: a\n        files: ^a/\n    -   id: hand\n        \
         files: ^a/\n        stages: [manual]\n",
    );
    repo.repo.commit("manual hook", "2030-01-02T00:00:00Z");
    assert_eq!(code(&repo.run(&[])), 0);
    assert_eq!(repo.calls(), ["a"]);
    let done = repo.run(&["--stage", "manual"]);
    assert_eq!(code(&done), 0, "{done:?}");
    // the calls of both runs: the second one ran the manual hook instead of being carried
    assert_eq!(repo.calls(), ["a", "hand"], "{done:?}");
}

#[test]
fn an_interrupted_run_stops_and_records_nothing() {
    let repo = Repo::new(&["slow"], "");
    let child = repo
        .command("landing", &[])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !repo.outside().join("calls").is_file() {
        assert!(started.elapsed() < Duration::from_secs(30), "no hook ran");
        std::thread::sleep(Duration::from_millis(50));
    }
    kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
    let done = child.wait_with_output().unwrap();
    assert_eq!(code(&done), 1, "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(err.contains("interrupted: nothing is recorded"), "{err}");
    assert_eq!(repo.noted(), "");
}

#[test]
fn a_missing_runner_exits_two_and_records_nothing() {
    let repo = Repo::new(&["a"], "");
    // a PATH with git and no prek, whatever this machine has installed
    let tools = repo.outside().join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|folder| folder.join("git"))
        .find(|file| file.is_file())
        .unwrap();
    std::os::unix::fs::symlink(git, tools.join("git")).unwrap();
    let done = repo
        .command("landing", &[])
        .env("PATH", &tools)
        .output()
        .unwrap();
    assert_eq!(code(&done), 2, "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(err.contains("on PATH"), "{err}");
    assert_eq!(repo.noted(), "");
}

#[test]
fn a_hook_whose_only_file_is_deleted_but_not_staged_ran_nothing() {
    let repo = Repo::new(&["a"], "");
    std::fs::remove_file(repo.repo.root().join("a/x")).unwrap();
    ran_nothing(&repo, &repo.run(&[]));
}

#[test]
fn a_wait_for_a_lock_before_a_recheck_is_not_counted() {
    let repo = Repo::new(&["a", "held-format"], "[run.locks]\ne2e = [\"a\"]\n");
    repo.repo.write("code.txt", "raw\n");
    repo.repo.commit("code", "2030-01-02T00:00:00Z");
    let result = repo.outside().join("result.json");
    let done = std::thread::scope(|scope| {
        let run = scope.spawn(|| {
            repo.run(&[
                "--fix",
                "--order",
                "config",
                "--result",
                result.to_str().unwrap(),
            ])
        });
        let started = Instant::now();
        while !repo.outside().join("calls.up").exists() {
            assert!(started.elapsed().as_secs() < 30, "the fixer never ran");
            std::thread::sleep(Duration::from_millis(20));
        }
        let lock = std::fs::File::options()
            .write(true)
            .open(repo.repo.root().join(".git/tierline/locks/e2e.lock"))
            .unwrap();
        lock.lock().unwrap();
        std::fs::write(repo.outside().join("calls.held"), "").unwrap();
        std::thread::sleep(Duration::from_secs(6));
        drop(lock);
        run.join().unwrap()
    });
    assert_eq!(code(&done), 0, "{done:?}");
    let result = std::fs::read_to_string(&result).unwrap();
    let result: Value = serde_json::from_str(&result).unwrap();
    assert!(result["run_s"].as_f64().unwrap() < 5.0, "{result}");
}

#[test]
fn a_record_names_the_host_only_when_asked() {
    for (more, named) in [(&[][..], false), (&["--record-host"][..], true)] {
        let repo = Repo::new(&["a"], "");
        let done = repo
            .command("landing", more)
            .env("HOSTNAME", "host-a")
            .output()
            .unwrap();
        assert_eq!(code(&done), 0, "{done:?}");
        let note = repo
            .repo
            .git_out(&["notes", "--ref=refs/notes/tierline", "show", "HEAD"]);
        assert_eq!(note.contains(r#""machine":"host-a""#), named, "{note}");
        assert_eq!(note.contains("machine"), named, "{note}");
    }
}

#[test]
fn a_dry_run_lists_the_hooks_of_a_shard_in_the_order_they_run() {
    let repo = Repo::new(&["a", "b"], "");
    seed(&repo, &[("a", "pass", 9.0), ("b", "fail", 1.0)]);
    let plan = repo.run(&["--no-carry", "--shards", "1", "--dry-run"]);
    assert_eq!(code(&plan), 0, "{plan:?}");
    let plan: Value = serde_json::from_slice(&plan.stdout).unwrap();
    // fail-first runs `b`, which failed before, ahead of the longer `a`
    assert_eq!(plan["shards"][0]["hooks"], json!(["b", "a"]), "{plan}");
}
