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

#[test]
fn mixed_zone_modes_enforce_only_the_enforced_zones() {
    use crate::flow::Zone;
    let zones = Zones {
        enforce: false,
        zones: [
            (
                "docs".to_owned(),
                Zone {
                    needs: vec!["^docs/".to_owned()],
                    safe: vec!["^other/".to_owned()],
                    enforce: Some(true),
                    ..Zone::default()
                },
            ),
            (
                "py".to_owned(),
                Zone {
                    needs: vec!["\\.py$".to_owned()],
                    safe: vec!["^other/".to_owned()],
                    enforce: None,
                    ..Zone::default()
                },
            ),
        ]
        .into(),
    };
    let config = "repos:\n  - repo: local\n    hooks:\n      - {id: docs, entry: md}\n      - {id: py, entry: ruff}\n";
    let found = select(&Request {
        config: Some(config),
        files: &[],
        changes: &[Change::file("other/a.txt")],
        full: None,
        full_on: &[],
        zones: &zones,
        narrow: &[],
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    });
    assert_eq!(ids(&found.selected), ["py"]);
    assert_eq!(found.skipped, ["docs"]);
    assert_eq!(found.would_skip, ["py"]);
    assert_eq!(
        found.zone_modes,
        [
            ("docs".to_owned(), "enforce".to_owned()),
            ("py".to_owned(), "shadow".to_owned()),
        ]
        .into()
    );
    assert_eq!(found.command, [vec!["prek", "run", "--all-files", "py"]]);
}
