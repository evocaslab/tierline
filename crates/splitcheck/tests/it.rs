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
            ("cycle", Some(2)),
            ("package", Some(2)),
            ("test-binaries", Some(2))
        ]
    );
    assert_eq!(rows[0]["path"], "x/src/a");
    assert_eq!(rows[0]["detail"], "-> x/src/b (x/src/a.rs)");
}

/// `README.md`: generated files are not counted.
#[test]
fn a_generated_file_counts_in_no_package_total_and_no_import_graph() {
    let dir = repo(&[
        (
            "splitcheck.toml",
            "[limits]\npackage-lines = 2\ncycle-modules = 1\n",
        ),
        ("x/Cargo.toml", "[package]\nname = \"app\"\n"),
        ("x/src/a.rs", "use crate::b::B;\n"),
        ("x/src/b.rs", "// @generated\nuse super::a::A;\n"),
        ("x/src/c.gen.rs", "\n\n\n"),
    ]);
    let done = run(&dir, &[]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
}

fn fails(dir: &TempDir) -> Vec<String> {
    out(&run(dir, &[]))
        .into_iter()
        .filter_map(|line| {
            let line = line.strip_prefix("FAIL ")?;
            line.split_once(':').map(|(unit, _)| unit.to_owned())
        })
        .collect()
}

#[test]
fn python_and_web_imports_and_crates_name_their_cycles() {
    let dir = repo(&[
        ("pkg/__init__.py", ""),
        ("pkg/a.py", "from pkg import b\n"),
        ("pkg/b.py", "def f():\n    from .a import x\n"),
        // Neither a type-only import nor one in a text closes a cycle.
        ("pkg/c.py", "import pkg.d\n"),
        (
            "pkg/d.py",
            "if TYPE_CHECKING:\n    import pkg.c\n\"\"\"\nimport pkg.c\n\"\"\"\n",
        ),
        ("web/package.json", "{}"),
        ("web/src/a.ts", "import { b } from \"./b.js\";\n"),
        (
            "web/src/b.ts",
            "export * from '@/c';\nimport type { A } from './a';\n",
        ),
        (
            "web/src/c.vue",
            "<script>\nimport a from './a'\n</script>\n",
        ),
        (
            "one/Cargo.toml",
            "[package]\nname = \"one\"\n[dependencies]\ntwo = { workspace = true }\n",
        ),
        (
            "two/Cargo.toml",
            "[package]\nname = \"two\"\n[dev-dependencies]\nalias = { package = \"one\", path = \"../one\" }\n",
        ),
    ]);
    assert_eq!(
        fails(&dir),
        [
            "crate-cycle one",
            "crate-cycle two",
            "cycle pkg/a.py",
            "cycle pkg/b.py",
            "cycle web/src/a.ts",
            "cycle web/src/b.ts",
            "cycle web/src/c.vue",
        ]
    );
}

#[test]
fn a_recorded_cycle_may_shrink_and_not_take_a_new_member() {
    let dir = repo(&[
        ("a.py", "import b\n"),
        ("b.py", "import c\n"),
        ("c.py", "import a\n"),
        ("d.py", ""),
    ]);
    assert_eq!(run(&dir, &["--record"]).status.code(), Some(0));
    write(dir.path(), "b.py", "import a\n");
    write(dir.path(), "a.py", "import b\n");
    assert_eq!(fails(&dir), Vec::<String>::new());
    write(dir.path(), "a.py", "import b\nimport d\n");
    write(dir.path(), "d.py", "import a\n");
    assert_eq!(fails(&dir), ["cycle d.py"]);
}

#[test]
fn a_forbidden_use_fails_when_new_or_used_by_more_files() {
    let rule = "[[forbidden]]\nfrom = \"core\"\nto = \"api*\"\nreason = \"core knows no API\"\n";
    let dir = repo(&[
        ("splitcheck.toml", rule),
        ("core/a.py", "from api import f\n"),
        ("api.py", ""),
        (
            "rs/Cargo.toml",
            "[package]\nname = \"core\"\n[dependencies]\ntokio = \"1\"\n",
        ),
    ]);
    assert_eq!(fails(&dir), ["forbidden core/a.py -> api.py"]);
    let done = run(&dir, &[]);
    assert!(out(&done)[0].contains("core knows no API"), "{done:?}");
    assert_eq!(run(&dir, &["--record"]).status.code(), Some(0));
    assert_eq!(run(&dir, &[]).status.code(), Some(0));
    write(dir.path(), "core/b.py", "import api\n");
    assert_eq!(fails(&dir), ["forbidden core/b.py -> api.py"]);
    write(
        dir.path(),
        "splitcheck.toml",
        "[[forbidden]]\nfrom = \"rs\"\nto = \"tokio\"\nreason = \"no runtime\"\n",
    );
    assert_eq!(fails(&dir), ["forbidden rs -> tokio"]);
    write(
        dir.path(),
        "splitcheck.toml",
        "[[forbidden]]\nfrom = \"a\"\nto = \"b\"\nreason = \" \"\n",
    );
    assert_eq!(run(&dir, &[]).status.code(), Some(2));
}

#[test]
fn co_change_reports_pairs_across_modules_and_never_fails() {
    let dir = repo(&[]);
    let commit = |paths: &[&str], text: &str| {
        for path in paths {
            write(dir.path(), path, text);
        }
        for args in [
            &["add", "-A"][..],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-qm",
                "c",
            ],
        ] {
            let done = Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .status()
                .unwrap();
            assert!(done.success());
        }
    };
    commit(&["x/a.py", "y/b.py", "x/c.py", "tests/test_a.py"], "1");
    commit(&["x/a.py", "y/b.py", "x/c.py", "tests/test_a.py"], "2");
    commit(&["x/a.py"], "3");
    // copied and generated files pair with nothing, by their first lines or their attributes
    write(
        dir.path(),
        ".gitattributes",
        "z/attr.py linguist-generated\n",
    );
    for text in ["1\n", "2\n"] {
        commit(&["w/d.py", "z/attr.py"], text);
        commit(&["w/e.py", "z/head.py"], &format!("# @generated\n{text}"));
    }
    let done = run(&dir, &["--co-change"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    assert_eq!(
        out(&done),
        [
            "co-change 100% 2x x/c.py <-> y/b.py",
            "co-change 67% 2x x/a.py <-> y/b.py"
        ]
    );
    assert_eq!(out(&run(&dir, &["--co-change", "1"])).len(), 1);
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

#[test]
fn a_crate_in_a_one_letter_folder_keeps_its_files_from_the_root_package() {
    let dir = repo(&[
        ("splitcheck.toml", "[limits]\npackage-lines = 1\n"),
        ("Cargo.toml", "[package]\nname = \"root\"\n"),
        ("a/Cargo.toml", "[package]\nname = \"sub\"\n"),
        ("a/src/lib.rs", "// one\n// two\n"),
    ]);
    let done = run(&dir, &["--json"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    let paths: Vec<String> = out(&done)
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .map(|row| row["path"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(paths, ["a"]);
}

#[test]
fn a_record_keeps_one_baseline_when_its_header_has_a_comment() {
    let dir = repo(&[
        (
            "splitcheck.toml",
            "[limits]\nfile-lines = 3\n\n[baseline] # recorded\n",
        ),
        ("a.py", BIG),
    ]);
    assert_eq!(run(&dir, &["--record"]).status.code(), Some(0));
    let done = run(&dir, &[]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
}

#[test]
fn a_record_refuses_to_drop_an_indented_table_after_the_baseline() {
    let text = "[baseline]\n\n  [limits]\n  file-lines = 3\n";
    let dir = repo(&[("splitcheck.toml", text), ("a.py", BIG)]);
    let done = run(&dir, &["--record"]);
    assert_ne!(done.status.code(), Some(0), "{done:?}");
    let kept = std::fs::read_to_string(dir.path().join("splitcheck.toml")).unwrap();
    assert_eq!(kept, text);
}

#[test]
fn copied_and_generated_manifests_and_test_files_count_nothing() {
    let dir = repo(&[
        (
            "splitcheck.toml",
            "[limits]\npackage-lines = 100\ntest-binaries = 1\n",
        ),
        ("x/Cargo.toml", "[package]\nname = \"app\"\n"),
        ("x/tests/one.rs", ""),
        ("x/tests/gone.rs", ""),
        ("x/tests/made.rs", "// @generated\n"),
        ("vendor/y/Cargo.toml", "[package]\nname = \"y\"\n"),
        ("vendor/y/tests/a.rs", ""),
        ("vendor/y/tests/b.rs", ""),
        ("x/fixtures/bad/Cargo.toml", "not a manifest ["),
    ]);
    let add = Command::new("git")
        .args(["add", "x/tests/gone.rs"])
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .status()
        .unwrap();
    assert!(add.success());
    std::fs::remove_file(dir.path().join("x/tests/gone.rs")).unwrap();
    let done = run(&dir, &[]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
}

#[test]
fn of_two_packages_with_one_name_the_shallower_is_depended_on() {
    let dir = repo(&[
        ("splitcheck.toml", "[limits]\ncycle-modules = 1\n"),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\n[dependencies]\nlib = \"1\"\n",
        ),
        (
            "lib/Cargo.toml",
            "[package]\nname = \"lib\"\n[dependencies]\napp = \"1\"\n",
        ),
        ("samples/one/lib/Cargo.toml", "[package]\nname = \"lib\"\n"),
    ]);
    assert_eq!(fails(&dir), ["crate-cycle app", "crate-cycle lib"]);
}

#[test]
fn a_file_marked_generated_closes_no_import_cycle() {
    let dir = repo(&[
        ("splitcheck.toml", "[limits]\ncycle-modules = 1\n"),
        (".gitattributes", "b.py linguist-generated\n"),
        ("a.py", "import b\n"),
        ("b.py", "import a\n"),
    ]);
    assert_eq!(fails(&dir), Vec::<String>::new());
}
