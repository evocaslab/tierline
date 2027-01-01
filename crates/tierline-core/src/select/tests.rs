use super::*;
use rstest::rstest;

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
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &[],
        narrow_enforce: false,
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

#[rstest]
#[case::uv_lock(CONFIG, "uv.lock", "full-on: uv.lock")]
#[case::pnpm_lock(CONFIG, "web/pnpm-lock.yaml", "full-on: web/")]
#[case::dev_flow_file(CONFIG, "dev-flow.toml", "full-on: dev-flow.toml")]
#[case::hook_config_without_base(
    CONFIG,
    ".pre-commit-config.yaml",
    "hook config changed without readable base config"
)]
#[case::generated_folder(CONFIG, "gen/x", "full-on: gen/x")]
#[case::broken_yaml("repos: [", "a", "cannot be read")]
#[case::not_a_hook_config("a: 1", "a", "cannot be read")]
#[case::meta_repo("repos: [{repo: meta, hooks: [{id: identity}]}]", "a", "meta")]
#[case::hook_id_with_a_colon(
    "repos: [{repo: local, hooks: [{id: 'a:b'}]}]",
    "a",
    "cannot be passed"
)]
fn some_changes_and_configs_ask_for_everything(
    #[case] config: &str,
    #[case] path: &str,
    #[case] reason: &str,
) {
    let found = of(config, &[path]);
    assert_eq!(found.mode, Mode::Full, "{path}");
    assert!(found.reason.unwrap().contains(reason), "{path}: {reason}");
    assert_ne!(found.command, Vec::<Vec<String>>::new());
}

#[test]
fn a_changed_submodule_asks_for_everything() {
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
fn a_path_that_is_not_utf8_asks_for_everything() {
    let found = of(CONFIG, &["docs/a\u{fffd}.md"]);
    assert_eq!(
        found.reason.as_deref(),
        Some("a path is not UTF-8: docs/a\u{fffd}.md")
    );
    assert_eq!(found.mode, Mode::Full);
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
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &[],
        narrow_enforce: false,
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
fn redefined_hook_forces_only_that_hook_and_top_level_change_forces_full() {
    use crate::flow::{Zone, ZoneMode};

    let base = "
default_stages: [pre-commit]
repos:
  - repo: https://example.com/a
    rev: v1
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
  - repo: local
    hooks:
      - {id: docs, entry: md, files: ^docs/}
";
    let head_one_hook = "
default_stages: [pre-commit]
repos:
  - repo: https://example.com/a
    rev: v1
    hooks:
      - {id: py, entry: ruff check, files: '\\.py$'}
  - repo: local
    hooks:
      - {id: docs, entry: md, files: ^docs/}
";
    // Even if a zone enforces skipping `py`, redefining `py` forces it to run.
    let zones = Zones {
        enforce: false,
        source: None,
        zones: [(
            "py".to_owned(),
            Zone {
                needs: vec!["^src/".to_owned()],
                safe: vec!["^\\.pre-commit-config\\.yaml$".to_owned()],
                mode: Some(ZoneMode::Enforce),
                ..Zone::default()
            },
        )]
        .into(),
    };
    let found = select(&Request {
        config: Some(head_one_hook),
        base_config: Some(base),
        files: &[],
        changes: &[Change::file(".pre-commit-config.yaml")],
        full: None,
        full_on: &[],
        zones: &zones,
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &[],
        narrow_enforce: false,
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    });
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(ids(&found.selected), ["py"]);
    assert_eq!(found.skipped, ["docs"]);

    // Bumping repo rev forces only hooks in that repo.
    let head_rev = base.replace("rev: v1", "rev: v2");
    let found = select(&Request {
        config: Some(&head_rev),
        base_config: Some(base),
        files: &[],
        changes: &[Change::file(".pre-commit-config.yaml")],
        full: None,
        full_on: &[],
        zones: &Zones::default(),
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &[],
        narrow_enforce: false,
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    });
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(ids(&found.selected), ["py"]);
    assert_eq!(found.skipped, ["docs"]);

    // Changing a top-level key outside `repos` forces a full run.
    let head_top = base.replace("default_stages: [pre-commit]", "default_stages: [pre-push]");
    let found = select(&Request {
        config: Some(&head_top),
        base_config: Some(base),
        files: &[],
        changes: &[Change::file(".pre-commit-config.yaml")],
        full: None,
        full_on: &[],
        zones: &Zones::default(),
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &[],
        narrow_enforce: false,
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    });
    assert_eq!(found.mode, Mode::Full);
    assert!(
        found
            .reason
            .unwrap()
            .contains("hook config top-level key changed")
    );
}

fn config_edit(head: &str, base: Option<&str>) -> Selection {
    select(&Request {
        config: Some(head),
        base_config: base,
        files: &[],
        changes: &[Change::file(".pre-commit-config.yaml")],
        full: None,
        full_on: &[],
        zones: &Zones::default(),
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &[],
        narrow_enforce: false,
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    })
}

#[test]
fn an_added_hook_is_forced_and_unreadable_or_missing_base_forces_full() {
    let base = "
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
";
    let head = "
repos:
  - repo: local
    hooks:
      - {id: py, entry: ruff, files: '\\.py$'}
      - {id: docs, entry: md, files: ^docs/}
";
    let found = config_edit(head, Some(base));
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(ids(&found.selected), ["docs"]);
    assert_eq!(found.skipped, ["py"]);

    let found = config_edit(head, Some("repos: [unclosed"));
    assert_eq!(found.mode, Mode::Full);
    assert!(found.reason.is_some());

    let found = config_edit(head, None);
    assert_eq!(found.mode, Mode::Full);
    assert!(
        found
            .reason
            .unwrap()
            .contains("without readable base config")
    );
}

fn periodic_record(
    ts: &str,
    result: &str,
    machine: Option<&str>,
    hooks: Option<Vec<crate::record::HookRun>>,
) -> crate::record::Record {
    crate::record::Record {
        schema: crate::record::SCHEMA.to_owned(),
        commit: "abc".to_owned(),
        tree: "t".to_owned(),
        tier: "nightly".to_owned(),
        result: result.to_owned(),
        tool: String::new(),
        ts: ts.to_owned(),
        run_s: None,
        machine: machine.map(str::to_owned),
        deferred: Some(Vec::new()),
        ran: None,
        hooks,
        shadow: None,
    }
}

fn periodic_zones() -> Zones {
    use crate::flow::{Zone, ZoneMode};

    Zones {
        enforce: false,
        source: None,
        zones: [
            (
                "web".to_owned(),
                Zone {
                    needs: vec!["^web/".to_owned()],
                    safe: vec!["^other/".to_owned()],
                    mode: Some(ZoneMode::Enforce),
                    requires_periodic: Some("nightly".to_owned()),
                    ..Zone::default()
                },
            ),
            (
                "guard".to_owned(),
                Zone {
                    needs: vec!["^guard/".to_owned()],
                    safe: vec!["^other/".to_owned()],
                    mode: Some(ZoneMode::Shadow),
                    ..Zone::default()
                },
            ),
        ]
        .into(),
    }
}

fn select_with_periodic(state: PeriodicState) -> Selection {
    let config = "
repos:
  - repo: local
    hooks:
      - {id: web, entry: x, files: '\\.ts$'}
      - {id: guard, entry: x, files: '\\.ts$'}
      - {id: docs, entry: x, files: ^docs/}
";
    let zones = periodic_zones();
    select(&Request {
        config: Some(config),
        base_config: None,
        files: &[],
        changes: &[Change::file("other/a.ts")],
        full: None,
        full_on: &[],
        zones: &zones,
        zone_file: None,
        periodic: &[("web".to_owned(), state)].into(),
        narrow: &[],
        narrow_enforce: false,
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    })
}

#[test]
fn per_zone_mode_and_periodic_freshness_gate_skips() {
    use crate::record::{HookResult, HookRun};
    use crate::time::timestamp;

    let now = timestamp("2030-01-02T12:00:00Z").unwrap();
    let pass_web = Some(vec![HookRun {
        id: "web".to_owned(),
        result: HookResult::Pass,
        s: Some(1.0),
    }]);
    let pass_other = Some(vec![HookRun {
        id: "other".to_owned(),
        result: HookResult::Pass,
        s: Some(1.0),
    }]);

    let ok = periodic_state(
        &[periodic_record(
            "2030-01-02T00:00:00Z",
            "pass",
            Some("host-a"),
            pass_web.clone(),
        )],
        "nightly",
        129_600.0,
        Some("host-a"),
        now,
        |c| c == "abc",
    );
    assert!(ok.ok);
    let found = select_with_periodic(ok);
    assert_eq!(ids(&found.selected), ["guard"]);
    assert_eq!(found.would_skip, ["guard"]);
    assert_eq!(found.skipped, ["web", "docs"]);

    let fresh =
        |result, machine, hooks| periodic_record("2030-01-02T00:00:00Z", result, machine, hooks);
    let failing = [
        periodic_state(&[], "nightly", 129_600.0, Some("host-a"), now, |_| true),
        periodic_state(
            &[fresh("fail", Some("host-a"), pass_web.clone())],
            "nightly",
            129_600.0,
            Some("host-a"),
            now,
            |_| true,
        ),
        periodic_state(
            &[periodic_record(
                "2029-12-30T00:00:00Z",
                "pass",
                Some("host-a"),
                pass_web.clone(),
            )],
            "nightly",
            129_600.0,
            Some("host-a"),
            now,
            |_| true,
        ),
        periodic_state(
            &[fresh("pass", Some("host-b"), pass_web.clone())],
            "nightly",
            129_600.0,
            Some("host-a"),
            now,
            |_| true,
        ),
        periodic_state(
            &[fresh("pass", Some("host-a"), pass_web)],
            "nightly",
            129_600.0,
            Some("host-a"),
            now,
            |_| false,
        ),
        periodic_state(
            &[fresh("pass", Some("host-a"), pass_other)],
            "nightly",
            129_600.0,
            Some("host-a"),
            now,
            |_| true,
        ),
    ];
    for state in failing {
        assert_eq!(ids(&select_with_periodic(state).selected), ["web", "guard"]);
    }
}

#[test]
fn extra_inputs_force_narrow_hook_without_forcing_unrelated_hooks() {
    use crate::flow::{Zone, ZoneMode};

    let config = "
repos:
  - repo: local
    hooks:
      - {id: ship, entry: x, files: ^scripts/ship/}
      - {id: docs, entry: x, files: ^docs/}
";
    let zones = Zones {
        enforce: false,
        source: None,
        zones: [(
            "ship".to_owned(),
            Zone {
                needs: vec!["^scripts/ship/".to_owned()],
                safe: vec!["^shared/".to_owned()],
                mode: Some(ZoneMode::Enforce),
                extra_inputs: vec!["^shared/lib\\.py$".to_owned()],
                ..Zone::default()
            },
        )]
        .into(),
    };
    let found = select(&Request {
        config: Some(config),
        base_config: None,
        files: &[],
        changes: &[Change::file("shared/lib.py")],
        full: None,
        full_on: &[],
        zones: &zones,
        zone_file: None,
        periodic: &BTreeMap::new(),
        narrow: &[],
        narrow_enforce: false,
        manifests: &[],
        stages: &["pre-commit"],
        runner: Runner::Prek,
    });
    assert_eq!(found.mode, Mode::Selective);
    assert_eq!(
        found.selected,
        [Picked {
            id: "ship".to_owned(),
            why: "extra-inputs: shared/lib.py".to_owned(),
        }]
    );
    assert_eq!(found.skipped, ["docs"]);
}

#[test]
fn zone_refs_match_winning_zone_and_fail_open_when_missing_or_unknown() {
    use crate::flow::{Zone, ZoneFile, ZoneMode};

    let config = "
repos:
  - repo: local
    hooks:
      - {id: docs, entry: x, files: '\\.(md|rs)$'}
";
    let zf = ZoneFile::parse(
        "zones:\n  special:\n    owner: platform\n    paths: ['^docs/special/']\n  docs:\n    paths: ['^docs/']\n  rust:\n    paths: ['^src/']\n",
    )
    .unwrap();
    let zones = Zones {
        enforce: false,
        source: None,
        zones: [(
            "docs".to_owned(),
            Zone {
                needs: vec!["zone:docs".to_owned()],
                safe: vec!["zone:rust".to_owned(), "zone:special".to_owned()],
                mode: Some(ZoneMode::Enforce),
                ..Zone::default()
            },
        )]
        .into(),
    };
    let run_with = |zf: Option<&ZoneFile>, zones: &Zones, path: &str| {
        select(&Request {
            config: Some(config),
            base_config: None,
            files: &[],
            changes: &[Change::file(path)],
            full: None,
            full_on: &[],
            zones,
            zone_file: zf,
            periodic: &BTreeMap::new(),
            narrow: &[],
            narrow_enforce: false,
            manifests: &[],
            stages: &["pre-commit"],
            runner: Runner::Prek,
        })
    };

    // File order: docs/special/a.md wins `special` (safe), NOT `docs` (needs) -> skipped.
    assert_eq!(
        run_with(Some(&zf), &zones, "docs/special/a.md").skipped,
        ["docs"]
    );
    // docs/guide.md wins `docs` (needs) -> runs.
    assert_eq!(
        ids(&run_with(Some(&zf), &zones, "docs/guide.md").selected),
        ["docs"]
    );
    // src/lib.rs wins `rust` (safe) -> skipped.
    assert_eq!(run_with(Some(&zf), &zones, "src/lib.rs").skipped, ["docs"]);
    // Missing zone file -> fails open (hook runs).
    assert_eq!(
        ids(&run_with(None, &zones, "src/lib.rs").selected),
        ["docs"]
    );
    // Unknown zone:<name> in needs or safe -> fails open (hook runs).
    for (needs, safe) in [
        (
            vec!["zone:missing".to_owned()],
            vec!["zone:rust".to_owned()],
        ),
        (
            vec!["zone:docs".to_owned()],
            vec!["zone:missing".to_owned()],
        ),
    ] {
        let bad = Zones {
            enforce: false,
            source: None,
            zones: [(
                "docs".to_owned(),
                Zone {
                    needs,
                    safe,
                    mode: Some(ZoneMode::Enforce),
                    ..Zone::default()
                },
            )]
            .into(),
        };
        assert_eq!(
            ids(&run_with(Some(&zf), &bad, "src/lib.rs").selected),
            ["docs"]
        );
    }
}

#[rstest::rstest]
#[case::no_time("")]
#[case::a_time_nobody_can_read("yesterday")]
#[case::a_time_ahead_of_now("2031-01-01T00:00:00Z")]
#[case::the_same_second("2030-01-02T00:00:00Z")]
fn a_failure_that_may_be_the_latest_periodic_record_is_not_passed_over(#[case] ts: &str) {
    use crate::record::{HookResult, HookRun};
    use crate::time::timestamp;

    let now = timestamp("2030-01-02T12:00:00Z").unwrap();
    let hooks = Some(vec![HookRun {
        id: "web".to_owned(),
        result: HookResult::Pass,
        s: Some(1.0),
    }]);
    // the failure comes first: among equal times the last one of the file must not win by its place
    let records = [
        periodic_record(ts, "fail", Some("host-a"), hooks.clone()),
        periodic_record("2030-01-02T00:00:00Z", "pass", Some("host-a"), hooks),
    ];
    let state = periodic_state(&records, "nightly", 129_600.0, Some("host-a"), now, |_| {
        true
    });
    assert!(!state.ok, "{state:?}");
}

#[test]
fn a_deferred_hook_has_no_periodic_pass() {
    let now = crate::time::timestamp("2030-01-02T01:00:00Z").unwrap();
    let hooks = Some(vec![crate::record::HookRun {
        id: "web".to_owned(),
        result: crate::record::HookResult::Pass,
        s: None,
    }]);
    for deferred in [Some(vec!["web".to_owned()]), None] {
        let mut record = periodic_record("2030-01-02T00:00:00Z", "pass", Some("h"), hooks.clone());
        record.deferred = deferred;
        let state = periodic_state(&[record], "nightly", 129_600.0, Some("h"), now, |_| true);
        assert!(state.passed_hooks.is_empty(), "{state:?}");
    }
}

#[test]
fn a_periodic_hook_id_passes_only_when_every_run_of_it_passed() {
    let hook = |result| crate::record::HookRun {
        id: "web".to_owned(),
        result,
        s: None,
    };
    let state = periodic_state(
        &[periodic_record(
            "2030-01-02T00:00:00Z",
            "pass",
            Some("host-a"),
            Some(vec![
                hook(crate::record::HookResult::Pass),
                hook(crate::record::HookResult::Fail),
            ]),
        )],
        "nightly",
        129_600.0,
        Some("host-a"),
        crate::time::timestamp("2030-01-02T01:00:00Z").unwrap_or_default(),
        |_| true,
    );
    assert!(state.ok, "{state:?}");
    assert_eq!(state.passed_hooks, Vec::<String>::new());
}
