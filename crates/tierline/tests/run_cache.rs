//! `run` with `TIERLINE_HOOK_CACHE=1` on a real git repo, with a fake `prek` that counts its calls.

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

/// The last word of a call is the hook id: a `red*` fails, the rest pass.
const PREK: &str = r#"#!/bin/sh
for id; do :; done
echo "$id" >>"$CALLS"
case $id in
red*) echo "boom $id"; exit 1 ;;
writes*) echo more >>ok/a.txt ;;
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
    fn new(ids: &[&str]) -> Self {
        let repo = Fixture::empty();
        repo.git(&["config", "user.name", "t"]);
        repo.git(&["config", "user.email", "t@t"]);
        repo.write(".pre-commit-config.yaml", &config(ids));
        repo.write("dev-flow.toml", "kind = \"tool\"\n");
        repo.write("ok/a.txt", "one\n");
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

    fn run_with_cache(&self, cache: Option<&str>) -> Output {
        let outside = self.outside();
        let home = outside.display().to_string();
        let path = format!(
            "{}:{}",
            outside.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let calls = outside.join("calls").display().to_string();
        let dir = outside.join("hook-cache").display().to_string();
        let mut envs = vec![
            ("HOME", home.as_str()),
            ("XDG_CONFIG_HOME", home.as_str()),
            ("PATH", path.as_str()),
            ("CALLS", calls.as_str()),
            ("TIERLINE_HOOK_CACHE_DIR", dir.as_str()),
            ("SKIP", ""),
            ("PREK_SKIP", ""),
        ];
        if let Some(value) = cache {
            envs.push(("TIERLINE_HOOK_CACHE", value));
        }
        self.repo
            .run_with(&["run", "--tier", "landing", "--no-carry", "--full"], &envs)
    }

    fn run(&self) -> Output {
        self.run_with_cache(Some("1"))
    }

    /// The hook ids the fake `prek` was called with, since the last look.
    fn calls(&self) -> Vec<String> {
        let path = self.outside().join("calls");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _none_yet = std::fs::remove_file(path);
        text.lines().map(str::to_owned).collect()
    }
}

fn stdout(done: &Output) -> String {
    String::from_utf8_lossy(&done.stdout).into_owned()
}

#[test]
fn a_pass_is_remembered_and_the_hook_does_not_run_again() {
    let repo = Repo::new(&["ok"]);
    let first = repo.run();
    assert_eq!(first.status.code(), Some(0), "{}", stdout(&first));
    assert_eq!(repo.calls(), ["ok"]);
    let second = repo.run();
    assert_eq!(second.status.code(), Some(0), "{}", stdout(&second));
    assert!(repo.calls().is_empty(), "the hook ran again");
    assert!(stdout(&second).contains("cached (unchanged "));
}

#[test]
fn the_cache_is_off_unless_asked_for() {
    let repo = Repo::new(&["ok"]);
    for cache in [None, Some("0")] {
        assert_eq!(repo.run_with_cache(cache).status.code(), Some(0));
        assert_eq!(repo.calls(), ["ok"]);
        assert_eq!(repo.run_with_cache(cache).status.code(), Some(0));
        assert_eq!(repo.calls(), ["ok"], "ran once more with {cache:?}");
    }
}

#[test]
fn an_edited_file_is_a_miss() {
    let repo = Repo::new(&["ok"]);
    repo.run();
    repo.calls();
    repo.repo.write("ok/a.txt", "two\n");
    let done = repo.run();
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(repo.calls(), ["ok"]);
    assert!(!stdout(&done).contains("cached"));
}

#[test]
fn an_edited_config_is_a_miss() {
    let repo = Repo::new(&["ok"]);
    repo.run();
    repo.calls();
    repo.repo.write(
        ".pre-commit-config.yaml",
        &format!("{}# changed\n", config(&["ok"])),
    );
    let done = repo.run();
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(repo.calls(), ["ok"]);
    assert!(!stdout(&done).contains("cached"));
}

#[test]
fn a_failing_hook_is_never_remembered() {
    let repo = Repo::new(&["red"]);
    repo.repo.write("red/a.txt", "x\n");
    for _ in 0..2 {
        let done = repo.run();
        assert_eq!(done.status.code(), Some(1), "{}", stdout(&done));
        assert_eq!(repo.calls(), ["red"]);
    }
}

#[test]
fn an_unwritable_cache_folder_is_no_cache() {
    let repo = Repo::new(&["ok"]);
    let blocker = repo.outside().join("hook-cache");
    std::fs::write(&blocker, "a file where the folder should be").unwrap();
    for _ in 0..2 {
        assert_eq!(repo.run().status.code(), Some(0));
        assert_eq!(repo.calls(), ["ok"]);
    }
}

#[test]
fn nothing_is_remembered_when_the_checkout_changed_during_the_run() {
    let repo = Repo::new(&["ok", "writes"]);
    repo.repo.write("writes/a.txt", "x\n");
    repo.run();
    repo.calls();
    repo.repo.write("ok/a.txt", "one\n");
    let done = repo.run();
    assert!(repo.calls().contains(&"ok".to_owned()), "{}", stdout(&done));
    assert!(!stdout(&done).contains("cached"));
}

/// A pass, then `change`: the hook has to run again.
fn runs_again_after(change: impl FnOnce(&Repo)) {
    let repo = Repo::new(&["ok"]);
    repo.run();
    assert_eq!(repo.calls(), ["ok"]);
    change(&repo);
    let done = repo.run();
    assert_eq!(done.status.code(), Some(0), "{}", stdout(&done));
    assert_eq!(repo.calls(), ["ok"], "{}", stdout(&done));
}

#[test]
fn a_changed_file_mode_is_a_miss() {
    runs_again_after(|repo| {
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(repo.repo.root().join("ok/a.txt"), mode).unwrap();
    });
}

#[test]
fn a_changed_index_is_a_miss() {
    runs_again_after(|repo| {
        repo.repo.write("ok/new.txt", "x\n");
        repo.run();
        repo.calls();
        repo.repo.git(&["add", "ok/new.txt"]);
    });
}

#[test]
fn another_head_commit_is_a_miss() {
    runs_again_after(|repo| {
        repo.repo
            .git(&["commit", "-q", "--amend", "-m", "another message"]);
    });
}
