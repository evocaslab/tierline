//! `splitcheck` over a real checkout.

#![expect(clippy::unwrap_used, reason = "a setup that fails, fails its test")]

use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

fn write(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

fn repo(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let done = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .status()
        .unwrap();
    assert!(done.success());
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn run(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_splitcheck"))
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap()
}

fn out(done: &Output) -> Vec<String> {
    String::from_utf8_lossy(&done.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

const SMALL: &str = "[limits]\nfile-lines = 3\n";
const BIG: &str = "1\n2\n3\n4\n";

#[test]
fn only_hand_written_source_files_over_the_limit_are_named() {
    let marked = format!("// @generated\n{BIG}");
    let dir = repo(&[
        ("splitcheck.toml", SMALL),
        (".gitattributes", "attr.py linguist-generated\n"),
        ("a.py", BIG),
        ("web/App.vue", BIG),
        ("notes.md", BIG),
        ("vendor/b.py", BIG),
        ("api/generated/c.ts", BIG),
        ("d.min.js", BIG),
        ("head.ts", &marked),
        ("attr.py", BIG),
    ]);
    let done = run(&dir, &[]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    assert_eq!(
        out(&done),
        [
            "FAIL file a.py: 4, limit 3: split it",
            "FAIL file web/App.vue: 4, limit 3: split it",
            "2 over a limit, 2 new or grown",
        ]
    );
}

#[test]
fn rust_packages_name_lines_test_binaries_and_cycles() {
    let dir = repo(&[
        (
            "splitcheck.toml",
            "[limits]\npackage-lines = 1\ncycle-modules = 1\n",
        ),
        ("x/Cargo.toml", "[package]\nname = \"app\"\n"),
        ("x/src/a.rs", "use crate::b::B;\n"),
        ("x/src/b.rs", "use super::a::A;\n"),
        ("x/tests/one.rs", ""),
        ("x/tests/two/main.rs", ""),
        ("x/tests/common/mod.rs", ""),
    ]);
    let done = run(&dir, &["--json"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    let rows: Vec<serde_json::Value> = out(&done)
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let found: Vec<_> = rows
        .iter()
        .map(|row| (row["unit"].as_str().unwrap(), row["measure"].as_u64()))
        .collect();
    assert_eq!(
        found,
        [
            ("cycle", Some(2)),
            ("package", Some(2)),
            ("test-binaries", Some(2))
        ]
    );
    assert!(rows[0]["detail"].as_str().unwrap().contains("a -> b"));
}

#[test]
fn a_recorded_unit_passes_until_it_grows_and_a_new_one_fails() {
    let dir = repo(&[
        ("splitcheck.toml", "# why\n[limits]\nfile-lines = 10\n"),
        ("tool.py", &"x\n".repeat(100)),
    ]);
    let done = run(&dir, &["--record"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let written = std::fs::read_to_string(dir.path().join("splitcheck.toml")).unwrap();
    assert!(written.starts_with("# why\n[limits]"), "{written}");
    write(dir.path(), "tool.py", &"x\n".repeat(102));
    assert_eq!(run(&dir, &[]).status.code(), Some(0));
    write(dir.path(), "tool.py", &"x\n".repeat(103));
    write(dir.path(), "new.sh", &"x\n".repeat(11));
    let done = run(&dir, &[]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    assert_eq!(
        out(&done),
        [
            "FAIL file new.sh: 11, limit 10: split it",
            "FAIL file tool.py: 103, recorded 100, limit 10: split it",
            "2 over a limit, 2 new or grown",
        ]
    );
}

#[test]
fn an_empty_record_still_refuses_the_first_unit() {
    let dir = repo(&[("a.py", "x\n")]);
    assert_eq!(run(&dir, &["--record"]).status.code(), Some(0));
    write(dir.path(), "a.py", &"x\n".repeat(1501));
    assert_eq!(run(&dir, &[]).status.code(), Some(1));
}

#[test]
fn what_cannot_be_judged_is_never_a_pass() {
    let cases = [
        "[limits]\nnope = 1\n",
        "[packages.app]\npackage-lines = 1\n",
        "[limits.language.cobol]\nfile-lines = 1\n",
    ];
    for text in cases {
        let dir = repo(&[("splitcheck.toml", text)]);
        assert_eq!(run(&dir, &[]).status.code(), Some(2), "{text}");
    }
    let dir = repo(&[("Cargo.toml", "[package")]);
    assert_eq!(run(&dir, &[]).status.code(), Some(2));
    assert_eq!(run(&dir, &["--config", "none.toml"]).status.code(), Some(2));
    std::fs::remove_dir_all(dir.path().join(".git")).unwrap();
    assert_eq!(run(&dir, &[]).status.code(), Some(2));
}
