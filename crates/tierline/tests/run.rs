//! `run` on a real git repo, with a fake `prek` that passes, fails or hangs by the hook id.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Output;

use common::Fixture;
use serde_json::{Value, json};

/// The last word of a call is the hook id: a `red*` fails, `slow` outlasts every limit, the rest pass.
const PREK: &str = "#!/bin/sh\nfor id; do :; done\necho \"$id\" >>\"$CALLS\"\ncase $id in red*) exit 1 ;; slow) sleep 20 ;; esac\n";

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
        let outside = self.outside();
        let home = outside.display().to_string();
        let path = format!(
            "{}:{}",
            outside.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let calls = outside.join("calls").display().to_string();
        let args = [&["run", "--tier", "landing"], more].concat();
        self.repo.run_with(
            &args,
            &[
                ("HOME", &home),
                ("XDG_CONFIG_HOME", &home),
                ("PATH", &path),
                ("CALLS", &calls),
                ("TIERLINE_GRACE", "0.2"),
                ("SKIP", ""),
                ("PREK_SKIP", ""),
            ],
        )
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

    let done = repo.run(&["--keep-going"]);
    assert_eq!(code(&done), 1, "{done:?}");
    assert_eq!(repo.calls(), ["a", "red1", "b", "red2"]);
    let out = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(out.contains("failed: red1, red2"), "{out}");
    assert_eq!(repo.note()["result"], "fail");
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
    repo.repo.write("b/x", "x\n");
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
