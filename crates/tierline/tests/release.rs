//! `tierline version release` on the cases of `tests/fixtures/release-cases.json`, which another reader of
//! `versions/0` can run too: `files` are committed, `version` is the answer, null for a refusal.

#![expect(
    clippy::unwrap_used,
    reason = "a case that cannot be built fails its test"
)]

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.current_dir(dir).args([
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "core.hooksPath=/dev/null",
    ]);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    assert!(command.args(args).status().unwrap().success(), "{args:?}");
}

/// A repository whose `main` holds `files`.
fn repo(files: &Value) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for (name, text) in files.as_object().unwrap() {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text.as_str().unwrap()).unwrap();
    }
    git(dir.path(), &["add", "-A"]);
    git(dir.path(), &["commit", "-q", "-m", "files"]);
    dir
}

fn release(dir: &Path, at: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tierline"))
        .args(["version", "release"])
        .arg(dir)
        .arg(format!("--ref={at}"))
        .output()
        .unwrap()
}

#[test]
fn every_case_reads_or_is_refused() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/release-cases.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let dir = repo(&case["files"]);
        let done = release(dir.path(), "main");
        let out = String::from_utf8_lossy(&done.stdout);
        match case["version"].as_str() {
            Some(version) => {
                assert_eq!(done.status.code(), Some(0), "{name}: {done:?}");
                assert_eq!(out, format!("{version}\n"), "{name}");
            }
            None => {
                assert_eq!(done.status.code(), Some(1), "{name}: {done:?}");
                assert_eq!(out, "", "{name}");
                assert!(!done.stderr.is_empty(), "{name}");
            }
        }
    }
}

#[test]
fn the_committed_value_is_read_not_the_working_tree() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/release-cases.json")).unwrap();
    let dir = repo(&cases[0]["files"]);
    std::fs::write(dir.path().join("Cargo.toml"), "not toml").unwrap();
    assert_eq!(
        String::from_utf8_lossy(&release(dir.path(), "main").stdout),
        "1.2.3\n"
    );
    // the default ref is origin/main, which this repository does not have
    let done = release(dir.path(), "origin/main");
    assert_eq!(done.status.code(), Some(1), "{done:?}");
}

#[test]
fn a_ref_that_git_would_read_as_an_option_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let done = release(dir.path(), "--output=x");
    assert_eq!(done.status.code(), Some(2), "{done:?}");
}
