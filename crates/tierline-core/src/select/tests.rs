use super::*;

const CONFIG: &str = "
default_stages: [pre-commit]
exclude: ^vendor/
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
      - {id: docs, entry: md, files: ^docs/}
      - {id: always, entry: x, files: ^nowhere/, always_run: true}
      - {id: every, entry: x}
      - {id: push, entry: x, files: '\\.py$', stages: [push]}
      - {id: by-hand, entry: x, stages: [manual]}
      - {id: script, entry: uv run --script scripts/c.py, files: ^src/}
";

fn run(config: &str, changes: &[Change], stages: &[&str], runner: Runner) -> Selection {
    select(&Request {
        config: Some(config),
        base_config: None,
        files: &[],
        changes,
        full: None,
        full_on: &["^gen/".to_owned()],
        zones: &Zones::default(),
        narrow: &[],
        manifests: &[],
        stages,
        runner,
    })
}

fn of(config: &str, paths: &[&str]) -> Selection {
    let changes: Vec<Change> = paths.iter().map(|path| Change::file(path)).collect();
    run(config, &changes, &["pre-commit", "pre-push"], Runner::Prek)
}

fn ids(list: &[Picked]) -> Vec<&str> {
    list.iter().map(|picked| picked.id.as_str()).collect()
}

fn one(hook: &str) -> String {
    format!("repos: [{{repo: local, hooks: [{{id: h, entry: x, {hook}}}]}}]")
}

#[test]
fn a_hook_runs_when_a_touched_path_passes_its_patterns() {
    let found = of(CONFIG, &["a.py"]);
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(ids(&found.selected), ["py", "always", "every", "push"]);
    assert_eq!(found.skipped, ["docs", "script"]);
    assert_eq!(
        found.command,
        [
            vec!["prek", "run", "--all-files", "py", "always", "every"],
            vec![
                "prek",
                "run",
                "--all-files",
                "--hook-stage",
                "pre-push",
                "push"
            ],
        ]
    );
}

#[test]
fn the_top_level_exclude_and_an_empty_diff_skip() {
    assert_eq!(
        ids(&of(CONFIG, &["vendor/a.py"]).selected),
        ["always", "every"]
    );
    assert_eq!(ids(&of(CONFIG, &[]).selected), ["always"]);
}

#[test]
fn a_touched_entry_file_selects_its_hook() {
    let found = of(CONFIG, &["scripts/c.py"]);
    assert!(found.selected.contains(&Picked {
        id: "script".to_owned(),
        why: "entry: scripts/c.py".to_owned(),
    }));
}

#[test]
fn stages_are_filtered_and_pre_commit_takes_one_id_a_call() {
    let changes = [Change::file("a.py")];
    let found = run(CONFIG, &changes, &["manual"], Runner::PreCommit);
    assert_eq!(ids(&found.selected), ["by-hand"]);
    assert_eq!(found.skipped, Vec::<String>::new());
    let found = run(CONFIG, &changes, &["pre-commit"], Runner::PreCommit);
    assert_eq!(
        found.command,
        [
            vec!["pre-commit", "run", "--all-files", "py"],
            vec!["pre-commit", "run", "--all-files", "always"],
            vec!["pre-commit", "run", "--all-files", "every"],
        ]
    );
}

#[test]
fn nothing_to_run_is_no_command() {
    let found = of(&one("files: ^a$"), &["b"]);
    assert_eq!(found.skipped, ["h"]);
    assert_eq!(found.command, Vec::<Vec<String>>::new());
}

#[test]
fn a_pattern_that_cannot_be_trusted_is_unknown() {
    for pattern in [r"'(?!a)'", r"'(a)\1'", "'[[a]'", r"'(?x) [ #]'"] {
        for key in ["files", "exclude"] {
            let found = of(&one(&format!("files: x, {key}: {pattern}")), &["b"]);
            assert_eq!(ids(&found.unknown), ["h"], "{key} {pattern}");
            assert_eq!(found.command.len(), 1);
        }
    }
}

#[test]
fn types_are_decided_by_the_extension_or_are_unknown() {
    let typed = one("files: '', types: [python]");
    assert_eq!(ids(&of(&typed, &["a.py"]).selected), ["h"]);
    assert_eq!(of(&typed, &["a.md"]).skipped, ["h"]);
    assert_eq!(ids(&of(&typed, &["bin/tool"]).unknown), ["h"]);
    let executable = one("files: '', types: [executable]");
    assert_eq!(ids(&of(&executable, &["a.py"]).unknown), ["h"]);
    let or = one("files: '', types_or: [python, pyi], exclude_types: [markdown]");
    assert_eq!(ids(&of(&or, &["a.pyi"]).selected), ["h"]);
    assert_eq!(of(&or, &["a.rs"]).skipped, ["h"]);
}

#[test]
fn duplicate_ids_are_one_id_in_each_of_their_stages() {
    let config = "repos: [{repo: local, hooks: [\
        {id: h, files: ^a, stages: [pre-commit]}, {id: h, files: ^b, stages: [pre-push]}]}]";
    let found = of(config, &["a"]);
    assert_eq!(ids(&found.selected), ["h"]);
    assert_eq!(found.skipped, Vec::<String>::new());
    assert_eq!(found.command.len(), 2);
}

#[test]
fn some_changes_and_configs_ask_for_everything() {
    let cases = [
        (CONFIG, "uv.lock", "full-on: uv.lock"),
        (CONFIG, "web/pnpm-lock.yaml", "full-on: web/"),
        (CONFIG, "dev-flow.toml", "full-on: dev-flow.toml"),
        (CONFIG, ".pre-commit-config.yaml", "full-on: .pre"),
        (CONFIG, "gen/x", "full-on: gen/x"),
        ("repos: [", "a", "cannot be read"),
        ("a: 1", "a", "cannot be read"),
        (
            "repos: [{repo: meta, hooks: [{id: identity}]}]",
            "a",
            "meta",
        ),
        (
            "repos: [{repo: local, hooks: [{id: 'a:b'}]}]",
            "a",
            "cannot be passed",
        ),
    ];
    for (config, path, reason) in cases {
        let found = of(config, &[path]);
        assert_eq!(found.mode, Mode::Full, "{path}");
        assert!(found.reason.unwrap().contains(reason), "{path}: {reason}");
        assert_ne!(found.command, Vec::<Vec<String>>::new());
    }
    let submodule = Change {
        submodule: true,
        ..Change::file("lib")
    };
    let found = run(CONFIG, &[submodule], &["pre-commit"], Runner::Prek);
    assert_eq!(found.reason.as_deref(), Some("a submodule changed: lib"));
    assert_eq!(found.command, [vec!["prek", "run", "--all-files"]]);
    assert_eq!(
        ids(&found.selected),
        ["py", "docs", "always", "every", "script"]
    );
}

#[test]
fn a_nested_config_asks_for_everything() {
    let found = select(&Request {
        config: Some(CONFIG),
        base_config: None,
        files: &["web/.pre-commit-config.yaml".to_owned()],
        changes: &[],
        full: None,
        full_on: &[],
        zones: &Zones::default(),
        narrow: &[],
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    });
    assert_eq!(found.mode, Mode::Full);
}

#[test]
fn the_raw_diff_gives_both_sides_of_a_rename_and_the_modes() {
    let raw = ":100644 100644 a b R090\0old\0new\0:100644 000000 a 0 D\0gone\0\
               :000000 160000 0 b A\0lib\0";
    let found = raw_changes(raw).unwrap();
    let paths: Vec<&str> = found.iter().map(|change| change.path.as_str()).collect();
    assert_eq!(paths, ["old", "new", "gone", "lib"]);
    assert!(found[3].submodule && !found[2].submodule);
    assert_eq!(raw_changes("nonsense\0"), None);
}

fn with_base(base: &str, new: &str, changes: &[Change], zones: &Zones) -> Selection {
    select(&Request {
        config: Some(new),
        base_config: Some(base),
        files: &[],
        changes,
        full: None,
        full_on: &[],
        zones,
        narrow: &[],
        manifests: &[],
        stages: &["pre-commit", "pre-push"],
        runner: Runner::Prek,
    })
}

#[test]
fn editing_one_hook_forces_only_that_hook() {
    let base = "\
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
      - {id: docs, entry: md, files: ^docs/}
";
    let new = "\
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff --fix, files: '\\.py$'}
      - {id: docs, entry: md, files: ^docs/}
";
    let found = with_base(
        base,
        new,
        &[Change::file(".pre-commit-config.yaml")],
        &Zones::default(),
    );
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(
        found.selected,
        [Picked {
            id: "py".to_owned(),
            why: "redefined in hook config".to_owned(),
        }]
    );
    assert_eq!(found.skipped, ["docs"]);
}

#[test]
fn adding_a_hook_forces_only_the_new_hook() {
    let base = "\
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
";
    let new = "\
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
      - {id: docs, entry: md, files: ^docs/}
";
    let found = with_base(
        base,
        new,
        &[Change::file(".pre-commit-config.yaml")],
        &Zones::default(),
    );
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(
        found.selected,
        [Picked {
            id: "docs".to_owned(),
            why: "redefined in hook config".to_owned(),
        }]
    );
    assert_eq!(found.skipped, ["py"]);
}

#[test]
fn changing_a_top_level_key_forces_a_full_run() {
    let base = "\
exclude: ^vendor/
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
";
    let new = "\
exclude: ^build/
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
";
    let found = with_base(
        base,
        new,
        &[Change::file(".pre-commit-config.yaml")],
        &Zones::default(),
    );
    assert_eq!(found.mode, Mode::Full);
    assert!(
        found.reason.unwrap().contains("exclude"),
        "expected top-level key name in full reason"
    );
}

#[test]
fn invalid_base_yaml_forces_a_full_run() {
    let new = "\
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
";
    let found = with_base(
        "repos: [",
        new,
        &[Change::file(".pre-commit-config.yaml")],
        &Zones::default(),
    );
    assert_eq!(found.mode, Mode::Full);
    assert!(found.reason.unwrap().contains("cannot be read"));
}

#[test]
fn a_zone_cannot_clear_a_redefined_hook() {
    let base = "\
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
      - {id: docs, entry: md, files: ^docs/}
";
    let new = "\
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
      - {id: docs, entry: md --strict, files: ^docs/}
";
    let mut zones = Zones {
        enforce: true,
        zones: std::collections::BTreeMap::new(),
    };
    zones.zones.insert(
        "docs".to_owned(),
        crate::flow::Zone {
            hooks: Vec::new(),
            needs: vec!["^docs/guide/".to_owned()],
            safe: vec!["^docs/".to_owned()],
        },
    );
    let found = with_base(
        base,
        new,
        &[
            Change::file(".pre-commit-config.yaml"),
            Change::file("docs/a.md"),
        ],
        &zones,
    );
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(
        found.selected,
        [Picked {
            id: "docs".to_owned(),
            why: "redefined in hook config".to_owned(),
        }]
    );
    assert_eq!(found.skipped, ["py"]);
    assert!(found.would_skip.is_empty());
}
