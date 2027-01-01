use super::*;
use crate::flow::{Zone, Zones};
use crate::select::{Mode, Runner, Selection, select};
use rstest::rstest;

const CONFIG: &str = "repos:\n-   repo: local\n    hooks:\n    -   id: cargo-test\n        entry: cargo test --workspace\n    -   id: other\n        entry: x\n";

/// `leaf` depends on nothing; `mid` on `core`; `app` on `mid` (inherited) and, in tests only, on `util`.
const MANIFESTS: [(&str, &str); 7] = [
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/skipped\"]\n[workspace.dependencies]\nmid = { path = \"crates/mid\" }\n",
    ),
    ("crates/core/Cargo.toml", "[package]\nname = \"core-x\"\n"),
    (
        "crates/mid/Cargo.toml",
        "[package]\nname = \"mid\"\n[target.'cfg(unix)'.dependencies]\ncore = { package = \"core-x\", path = \"../core\" }\n",
    ),
    (
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\nbuild = \"gen.rs\"\n[dependencies]\nmid = { workspace = true }\nserde = \"1\"\n[dev-dependencies]\nutil = { path = \"../../tools/util\" }\n",
    ),
    ("crates/leaf/Cargo.toml", "[package]\nname = \"leaf\"\n"),
    (
        "crates/skipped/Cargo.toml",
        "[package]\nname = \"skipped\"\n",
    ),
    ("tools/util/Cargo.toml", "[package]\nname = \"util\"\n"),
];

fn manifests(change: &[(&str, &str)]) -> Vec<Manifest> {
    let mut texts: BTreeMap<&str, &str> = MANIFESTS.into_iter().collect();
    texts.extend(change.iter().copied());
    texts
        .into_iter()
        .map(|(path, text)| Manifest {
            path: path.to_owned(),
            text: text.to_owned(),
        })
        .collect()
}

fn select_with(manifests: &[Manifest], changes: &[Change], narrow_enforce: bool) -> Selection {
    select(&Request {
        config: Some(CONFIG),
        base_config: None,
        files: &[],
        changes,
        full: None,
        full_on: &[],
        zones: &Zones::default(),
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &["cargo-test".to_owned()],
        narrow_enforce,
        manifests,
        stages: &["pre-commit"],
        runner: Runner::Prek,
    })
}

fn run(manifests: &[Manifest], changes: &[Change], zones: &Zones) -> Vec<Narrowed> {
    select(&Request {
        config: Some(CONFIG),
        base_config: None,
        files: &[],
        changes,
        full: None,
        full_on: &[],
        zones,
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &["cargo-test".to_owned()],
        narrow_enforce: false,
        manifests,
        stages: &["pre-commit"],
        runner: Runner::Prek,
    })
    .narrowed
}

/// The package names narrowed to, `None` for the whole hook.
fn packages(manifests: &[Manifest], paths: &[&str]) -> Option<Vec<String>> {
    let changes: Vec<Change> = paths.iter().map(|path| Change::file(path)).collect();
    let found = run(manifests, &changes, &Zones::default());
    let narrowed = found.first()?;
    assert_eq!((found.len(), narrowed.id.as_str()), (1, "cargo-test"));
    Some(
        narrowed
            .args
            .chunks(2)
            .map(|pair| {
                assert_eq!(pair[0], "--package");
                pair[1].clone()
            })
            .collect(),
    )
}

#[rstest]
#[case::leaf_alone(&["crates/leaf/src/lib.rs"], &["leaf"])]
#[case::app_alone(&["crates/app/src/main.rs"], &["app"])]
#[case::core_and_its_dependents(&["crates/core/src/lib.rs"], &["app", "core-x", "mid"])]
// a path dependency outside `members` is a member all the same
#[case::path_dependency_outside_members(&["tools/util/src/lib.rs"], &["app", "util"])]
#[case::two_changes(&["crates/leaf/a.rs", "crates/mid/Cargo.toml"], &["app", "leaf", "mid"])]
fn a_change_reaches_its_package_and_the_dependents_of_it(
    #[case] paths: &[&str],
    #[case] want: &[&str],
) {
    let found = manifests(&[]);
    assert_eq!(packages(&found, paths).unwrap(), want, "{paths:?}");
}

#[test]
fn a_doubt_leaves_the_hook_whole() {
    let found = manifests(&[]);
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        "README.md",
        "crates/leaf/build.rs",
        "crates/app/gen.rs",
        "crates/skipped/src/lib.rs",
        "crates/gone/src/lib.rs",
    ] {
        assert_eq!(
            packages(&found, &["crates/leaf/src/lib.rs", path]),
            None,
            "{path}"
        );
    }
    let link = Change {
        symlink: true,
        ..Change::file("crates/leaf/a")
    };
    assert_eq!(run(&found, &[link], &Zones::default()).first(), None);
    assert_eq!(packages(&found, &[]), None);
    for (path, text) in [
        ("Cargo.toml", "[package]\nname = \"one\"\n"),
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/**\"]\n"),
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n[patch.crates-io]\nserde = { path = \"x\" }\n",
        ),
        ("crates/core/Cargo.toml", "not toml ="),
        (
            "crates/leaf/Cargo.toml",
            "[package]\nname = \"leaf\"\n[dependencies]\nx = { path = \"../none\" }\n",
        ),
    ] {
        let broken = manifests(&[(path, text)]);
        assert_eq!(
            packages(&broken, &["crates/leaf/src/lib.rs"]),
            None,
            "{text}"
        );
    }
}

#[test]
fn a_build_script_in_another_package_leaves_the_hook_whole() {
    let found = manifests(&[(
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\nbuild = \"../leaf/gen.rs\"\n",
    )]);
    assert_eq!(packages(&found, &["crates/leaf/gen.rs"]), None);
}

#[test]
fn an_extra_input_outside_every_package_leaves_the_hook_whole() {
    let zone = Zone {
        needs: vec!["^crates/".to_owned()],
        safe: vec!["^shared/".to_owned()],
        extra_inputs: vec!["^shared/schema\\.json$".to_owned()],
        ..Zone::default()
    };
    let zones = Zones {
        enforce: false,
        source: None,
        zones: [("cargo-test".to_owned(), zone)].into(),
    };
    let changes = [
        Change::file("shared/schema.json"),
        Change::file("crates/leaf/src/lib.rs"),
    ];
    assert_eq!(run(&manifests(&[]), &changes, &zones), []);
}

#[test]
fn a_path_a_zone_of_the_hook_calls_safe_does_not_widen() {
    let zone = Zone {
        hooks: Vec::new(),
        needs: vec!["^crates/".to_owned()],
        safe: vec!["^docs/".to_owned()],
        ..Zone::default()
    };
    let zones = Zones {
        enforce: false,
        source: None,
        zones: [("cargo-test".to_owned(), zone)].into(),
    };
    let changes = [
        Change::file("docs/a.md"),
        Change::file("crates/leaf/src/lib.rs"),
    ];
    let found = run(&manifests(&[]), &changes, &zones);
    assert_eq!(found[0].args, ["--package", "leaf"]);
}

#[test]
fn enforce_mode_emits_narrowed_command_for_single_crate_diff() {
    let found = select_with(
        &manifests(&[]),
        &[Change::file("crates/leaf/src/lib.rs")],
        true,
    );
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(
        found.narrowed,
        [Narrowed {
            id: "cargo-test".to_owned(),
            args: vec!["--package".to_owned(), "leaf".to_owned()],
        }]
    );
    assert_eq!(
        found.command,
        [
            vec!["prek", "run", "--all-files", "other"],
            vec![
                "env",
                "TIERLINE_PACKAGES=--package leaf",
                "prek",
                "run",
                "--all-files",
                "cargo-test",
            ],
        ]
    );
}

#[test]
fn shadow_mode_keeps_whole_command_and_populates_narrowed() {
    let found = select_with(
        &manifests(&[]),
        &[Change::file("crates/leaf/src/lib.rs")],
        false,
    );
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(
        found.narrowed,
        [Narrowed {
            id: "cargo-test".to_owned(),
            args: vec!["--package".to_owned(), "leaf".to_owned()],
        }]
    );
    assert_eq!(
        found.command,
        [vec!["prek", "run", "--all-files", "cargo-test", "other"]]
    );
}

#[test]
fn workspace_root_and_unmapped_changes_fail_open_in_enforce_mode() {
    let found = manifests(&[]);
    for path in ["Cargo.toml", "README.md"] {
        let selection = select_with(
            &found,
            &[Change::file("crates/leaf/src/lib.rs"), Change::file(path)],
            true,
        );
        assert_eq!(selection.mode, Mode::Selective, "{path}");
        assert_eq!(selection.narrowed, Vec::<Narrowed>::new(), "{path}");
        assert_eq!(
            selection.command,
            [vec!["prek", "run", "--all-files", "cargo-test", "other"]],
            "{path}"
        );
    }
    let lock = select_with(
        &found,
        &[
            Change::file("crates/leaf/src/lib.rs"),
            Change::file("Cargo.lock"),
        ],
        true,
    );
    assert_eq!(lock.mode, Mode::Full);
    assert_eq!(lock.narrowed, Vec::<Narrowed>::new());
    assert_eq!(lock.command, [vec!["prek", "run", "--all-files"]]);
}

#[test]
fn the_root_package_is_a_dependent_of_the_members_it_needs() {
    let found = manifests(&[(
        "Cargo.toml",
        "[package]\nname = \"rootpkg\"\n[dependencies]\ncore = { package = \"core-x\", path = \"crates/core\" }\n\
         [workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/skipped\"]\n\
         [workspace.dependencies]\nmid = { path = \"crates/mid\" }\n",
    )]);
    assert_eq!(
        packages(&found, &["crates/core/src/lib.rs"]).unwrap(),
        ["app", "core-x", "mid", "rootpkg"]
    );
}

#[test]
fn a_dependency_of_an_excluded_crate_is_no_member() {
    let found = manifests(&[
        (
            "crates/skipped/Cargo.toml",
            "[package]\nname = \"skipped\"\n[dependencies]\nextra = { path = \"../../tools/extra\" }\n",
        ),
        ("tools/extra/Cargo.toml", "[package]\nname = \"extra\"\n"),
        (
            "crates/leaf/Cargo.toml",
            "[package]\nname = \"leaf\"\n[dependencies]\nskipped = { path = \"../skipped\" }\n",
        ),
    ]);
    assert_eq!(packages(&found, &["tools/extra/src/lib.rs"]), None);
}

#[test]
fn a_zone_that_waits_for_a_periodic_run_drops_nothing_without_it() {
    let zone = Zone {
        needs: vec!["^crates/".to_owned()],
        safe: vec!["^docs/".to_owned()],
        requires_periodic: Some("nightly".to_owned()),
        ..Zone::default()
    };
    let zones = Zones {
        enforce: false,
        source: None,
        zones: [("cargo-test".to_owned(), zone)].into(),
    };
    let changes = [
        Change::file("docs/a.md"),
        Change::file("crates/leaf/src/lib.rs"),
    ];
    assert_eq!(run(&manifests(&[]), &changes, &zones), []);
}

#[test]
fn a_redefined_hook_is_not_narrowed() {
    let zone = Zone {
        needs: vec!["^crates/".to_owned()],
        safe: vec!["^\\.pre-commit-config\\.yaml$".to_owned()],
        ..Zone::default()
    };
    let zones = Zones {
        enforce: false,
        source: None,
        zones: [("cargo-test".to_owned(), zone)].into(),
    };
    let base = CONFIG.replace("cargo test --workspace", "cargo test");
    let found = select(&Request {
        config: Some(CONFIG),
        base_config: Some(&base),
        files: &[],
        changes: &[
            Change::file(".pre-commit-config.yaml"),
            Change::file("crates/leaf/src/lib.rs"),
        ],
        full: None,
        full_on: &[],
        zones: &zones,
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &["cargo-test".to_owned()],
        narrow_enforce: false,
        manifests: &manifests(&[]),
        stages: &["pre-commit"],
        runner: Runner::Prek,
    });
    assert_eq!(found.mode, Mode::Selective, "{found:?}");
    assert_eq!(found.narrowed, []);
}
