use super::*;

/// A checkout of files held in memory.
struct Memory(BTreeMap<String, String>);

impl Memory {
    fn new(files: &[(&str, &str)]) -> Self {
        Self(
            files
                .iter()
                .map(|&(path, text)| (path.to_owned(), text.to_owned()))
                .collect(),
        )
    }
}

impl Checkout for Memory {
    fn read(&self, path: &str) -> Option<String> {
        self.0.get(path).cloned()
    }
    fn read_strict(&self, path: &str) -> Option<Result<String, String>> {
        self.read(path).map(Ok)
    }
    fn is_file(&self, path: &str) -> bool {
        self.0.contains_key(path)
    }
    fn is_dir(&self, _path: &str) -> bool {
        false
    }
    fn files_in(&self, _path: &str) -> Vec<String> {
        Vec::new()
    }
    fn script(&self, _word: &str) -> Option<String> {
        None
    }
    fn git(&self, _args: &[&str]) -> (i32, String) {
        (
            0,
            self.0
                .keys()
                .flat_map(|path| [path.as_str(), "\0"])
                .collect(),
        )
    }
    fn just_dump(&self) -> Option<serde_json::Value> {
        None
    }
    fn atlas_check(&self) -> Option<i32> {
        None
    }
}

const MANIFEST: &str = "[package]\nname = \"app\"\n";

fn only(files: &[(&str, &str)], limits: &Limits) -> CrateReport {
    let mut found = report(&Memory::new(files), limits).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    found.remove(0)
}

fn cycles_of(files: &[(&str, &str)]) -> Vec<Vec<String>> {
    let mut all = vec![("Cargo.toml", MANIFEST)];
    all.extend_from_slice(files);
    only(&all, &Limits::default()).cycles
}

#[test]
fn each_form_of_use_closes_a_cycle() {
    let forms = [
        "use crate::a::X;",
        "use crate::{a, c};",
        "use super::a::X;",
        "fn f() { crate::a::g(); }",
        "fn f() -> super::a::X { todo!() }",
        "fn f() { routes!(crate::a::g); }",
        "mod inner { use super::super::a::X; }",
        "use crate::A;",
    ];
    for form in forms {
        let found = cycles_of(&[
            ("src/lib.rs", "mod a;\nmod b;\npub use a::A;\n"),
            ("src/a.rs", "use crate::b::Y;"),
            ("src/b/mod.rs", form),
        ]);
        assert_eq!(found, [["a", "b"]], "{form}");
    }
}

#[test]
fn what_is_no_use_between_modules_closes_none() {
    let forms = [
        "use a::X;",
        "use self::a::X;",
        "// crate::a\nconst S: &str = \"crate::a\";",
        "#[cfg(test)]\nmod tests { use crate::a::X; }",
        "pub(in crate::a) fn f() {}",
        "mod inner { use super::a; }",
    ];
    for form in forms {
        let found = cycles_of(&[("src/a.rs", "use crate::b::Y;"), ("src/b.rs", form)]);
        assert!(found.is_empty(), "{form}: {found:?}");
    }
}

#[test]
fn a_cycle_over_three_modules_is_one_group_with_its_uses() {
    let report = only(
        &[
            ("Cargo.toml", MANIFEST),
            ("src/a.rs", "use crate::b::X;"),
            ("src/b.rs", "use crate::c::X;"),
            ("src/c/d.rs", "use crate::a::X;"),
            ("src/e.rs", "use crate::a::X;"),
        ],
        &Limits::default(),
    );
    assert_eq!(report.cycles, [["a", "b", "c"]]);
    assert_eq!(
        report.cycle_edges,
        [
            "a -> b (src/a.rs)",
            "b -> c (src/b.rs)",
            "c -> a (src/c/d.rs)"
        ]
    );
    assert_eq!(report.breaches, Vec::<String>::new());
}

#[test]
fn lines_and_test_binaries_are_counted_per_package() {
    let files = [
        ("Cargo.toml", "[workspace]\nmembers = [\"x\"]\n"),
        ("x/Cargo.toml", MANIFEST),
        ("x/src/lib.rs", "// 1\n// 2\n"),
        ("x/src/bin/tool.rs", "fn main() {}\n"),
        ("x/tests/one.rs", ""),
        ("x/tests/two/main.rs", ""),
        ("x/tests/two/part.rs", ""),
        ("x/tests/common/mod.rs", ""),
        ("x/examples/e.rs", "fn main() {}\n"),
        ("x/inner/Cargo.toml", "[package]\nname = \"inner\"\n"),
        ("x/inner/src/lib.rs", "// 1\n"),
    ];
    let found = report(&Memory::new(&files), &Limits::default()).unwrap();
    let numbers: Vec<_> = found
        .iter()
        .map(|r| (r.name.as_str(), r.src_lines, r.test_binaries))
        .collect();
    assert_eq!(numbers, [("app", 3, 2), ("inner", 1, 0)]);
}

#[test]
fn declared_tests_count_once() {
    let cases = [
        ("autotests = false\n[[test]]\nname = \"it\"\n", 1),
        ("[[test]]\nname = \"one\"\nharness = false\n", 1),
        ("[[test]]\nname = \"one\"\npath = \"tests/one.rs\"\n", 1),
        ("[[test]]\nname = \"more\"\npath = \"other/more.rs\"\n", 2),
    ];
    for (extra, expected) in cases {
        let manifest = format!("{MANIFEST}{extra}");
        let got = only(
            &[("Cargo.toml", &manifest), ("tests/one.rs", "")],
            &Limits::default(),
        );
        assert_eq!(got.test_binaries, expected, "{extra}");
    }
}

#[test]
fn limits_break_and_a_package_limit_wins() {
    let files = [
        ("Cargo.toml", MANIFEST),
        ("src/a.rs", "use crate::b::X;\n"),
        ("src/b.rs", "use crate::a::X;\n"),
        ("tests/one.rs", ""),
        ("tests/two.rs", ""),
    ];
    let tight = Limits {
        all: CrateLimits {
            max_src_lines: Some(1),
            max_test_binaries: None,
            max_cycle_modules: Some(1),
        },
        package: BTreeMap::new(),
    };
    let found = only(&files, &tight).breaches;
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].starts_with("2 lines in src, limit 1"));
    assert!(found[1].starts_with("2 test binaries, limit 1"));
    assert!(found[2].starts_with("2 modules in one cycle, limit 1"));
    let mut wide = tight;
    wide.package.insert(
        "app".to_owned(),
        CrateLimits {
            max_src_lines: Some(2),
            max_test_binaries: Some(2),
            max_cycle_modules: Some(2),
        },
    );
    assert_eq!(only(&files, &wide).breaches, Vec::<String>::new());
}

#[test]
fn what_cannot_be_read_is_never_a_pass() {
    let broken = [("Cargo.toml", "[package"), ("src/lib.rs", "")];
    report(&Memory::new(&broken), &Limits::default()).unwrap_err();
    let files = [("Cargo.toml", MANIFEST), ("src/a.rs", "fn (")];
    let strict = Limits {
        all: CrateLimits {
            max_cycle_modules: Some(9),
            ..CrateLimits::default()
        },
        package: BTreeMap::new(),
    };
    let found = only(&files, &strict);
    assert_eq!(found.unparsed, ["src/a.rs"]);
    assert!(found.breaches[0].starts_with("cycles unknown"));
}
