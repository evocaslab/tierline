//! `select` on real git repos.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use common::{Fixture, lines};
use serde_json::{Value, json};

const CONFIG: &str = "\
exclude: ^vendor/
repos:
  - repo: local
    hooks:
      - {id: py, name: py, language: system, entry: ruff, files: '\\.py$'}
      - {id: docs, name: docs, language: system, entry: md, files: ^docs/}
      - {id: always, name: a, language: system, entry: x, files: ^none/, always_run: true}
      - {id: push, name: p, language: system, entry: x, files: ^src/, stages: [pre-push]}
      - {id: odd, name: o, language: system, entry: x, files: '(?<!a)b', stages: [manual]}
      - {id: exe, name: e, language: system, entry: x, files: ^src/, types: [executable], stages: [manual]}
";

/// A repo with the config and two files on `main`, and a branch to change.
fn repo() -> Fixture {
    let repo = Fixture::empty();
    repo.write(".pre-commit-config.yaml", CONFIG);
    repo.write(
        "docs/a.md",
        "a page that is long enough to be found again after a move\n",
    );
    repo.write("src/app.py", "print()\n");
    repo.commit("base", "2030-01-01T00:00:00Z");
    repo.git(&["switch", "-q", "-c", "work"]);
    repo
}

fn commit(repo: &Fixture) {
    repo.commit("work", "2030-01-02T00:00:00Z");
}

fn select(repo: &Fixture, more: &[&str]) -> Value {
    let args = [&["select", "--base", "main"], more].concat();
    let done = repo.run(&args);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let out = lines(&done.stdout);
    assert_eq!(out.len(), 1);
    serde_json::from_str(&out[0]).unwrap()
}

fn ids(answer: &Value, key: &str) -> Vec<String> {
    answer[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            item["id"]
                .as_str()
                .or_else(|| item.as_str())
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[test]
fn a_deletion_alone_selects_its_hook() {
    let repo = repo();
    std::fs::remove_file(repo.root().join("docs/a.md")).unwrap();
    commit(&repo);
    let answer = select(&repo, &[]);
    assert_eq!(answer["schema_version"], 1);
    assert_eq!(answer["mode"], "selective");
    assert_eq!(answer["reason"], Value::Null);
    assert_eq!(answer["base"], repo.git_out(&["rev-parse", "main"]));
    assert_eq!(answer["head"], repo.git_out(&["rev-parse", "HEAD"]));
    assert_eq!(ids(&answer, "selected"), ["docs", "always"]);
    assert_eq!(ids(&answer, "skipped"), ["py", "push"]);
    assert_eq!(
        answer["command"],
        json!([["prek", "run", "--all-files", "docs", "always"]])
    );
}

#[test]
fn a_rename_counts_on_both_sides() {
    let repo = repo();
    repo.git(&["mv", "docs/a.md", "src/a.py"]);
    commit(&repo);
    let answer = select(&repo, &[]);
    assert_eq!(ids(&answer, "selected"), ["py", "docs", "always", "push"]);
}

#[test]
fn the_top_level_exclude_and_the_stages_count() {
    let repo = repo();
    repo.write("vendor/x.py", "x\n");
    commit(&repo);
    assert_eq!(ids(&select(&repo, &[]), "selected"), ["always"]);
    repo.write("src/app.py", "print(1)\n");
    commit(&repo);
    let answer = select(&repo, &["--stage", "pre-push", "--runner", "pre-commit"]);
    assert_eq!(ids(&answer, "selected"), ["py", "always", "push"]);
    assert_eq!(
        answer["command"][2],
        json!([
            "pre-commit",
            "run",
            "--all-files",
            "--hook-stage",
            "pre-push",
            "push"
        ])
    );
}

#[test]
fn a_pattern_or_a_type_nobody_can_decide_is_unknown() {
    let repo = repo();
    repo.write("src/app.py", "print(1)\n");
    commit(&repo);
    let answer = select(&repo, &["--stage", "manual"]);
    assert_eq!(ids(&answer, "unknown"), ["odd", "exe"]);
}

#[test]
fn work_that_is_not_committed_counts() {
    let repo = repo();
    repo.write("docs/new.md", "new\n");
    repo.write("src/app.py", "print(1)\n");
    let answer = select(&repo, &[]);
    assert_eq!(ids(&answer, "selected"), ["py", "docs", "always", "push"]);
}

#[test]
fn full_on_of_dev_flow_toml_runs_everything_and_check_takes_the_table() {
    let repo = Fixture::good();
    repo.replace(
        "dev-flow.toml",
        "tool = \"0.1.0\"\n",
        "tool = \"0.1.0\"\n[select]\nfull-on = [\"^gen/\"]\n",
    );
    repo.commit("table", "2030-01-01T00:00:00Z");
    repo.passes();
    repo.git(&["branch", "old"]);
    repo.write("gen/x", "x\n");
    commit(&repo);
    let done = repo.run(&["select", "--base", "old"]);
    let answer: Value = serde_json::from_str(&lines(&done.stdout)[0]).unwrap();
    assert_eq!(answer["mode"], "full");
    assert_eq!(answer["reason"], "full-on: gen/x");
    assert_eq!(answer["command"][0], json!(["prek", "run", "--all-files"]));
}

#[test]
fn no_merge_base_runs_everything() {
    let repo = repo();
    for base in ["nowhere", "-x"] {
        let done = repo.run(&["select", &format!("--base={base}")]);
        let answer: Value = serde_json::from_str(&lines(&done.stdout)[0]).unwrap();
        assert_eq!(answer["mode"], "full");
        assert_eq!(answer["base"], Value::Null);
    }
    repo.git(&["switch", "-q", "--orphan", "alone"]);
    repo.write(".pre-commit-config.yaml", CONFIG);
    commit(&repo);
    let answer = select(&repo, &[]);
    assert_eq!(answer["mode"], "full");
    assert!(
        answer["reason"]
            .as_str()
            .unwrap()
            .starts_with("no merge base")
    );
}

/// The repo of [`repo`] with a zone of the `docs` hook on the base branch.
fn zoned(mode: &str) -> Fixture {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    repo.write(
        "dev-flow.toml",
        &format!(
            "kind = \"tool\"\n[select]\n{mode}[select.zones.docs]\nneeds = [\"^docs/guide/\"]\nsafe = [\"^docs/\"]\n"
        ),
    );
    repo.commit("zones", "2030-01-01T01:00:00Z");
    repo.git(&["switch", "-q", "-C", "work"]);
    repo
}

#[test]
fn a_zone_only_reports_a_skip_until_the_file_enforces_it() {
    for (mode, more) in [("", &[][..]), ("mode = \"enforce\"\n", &["--shadow"])] {
        let repo = zoned(mode);
        repo.write("docs/a.md", "new\n");
        commit(&repo);
        let answer = select(&repo, more);
        assert_eq!(answer["would_skip"], json!(["docs"]));
        assert_eq!(ids(&answer, "selected"), ["docs", "always"]);
        assert_eq!(
            answer["command"],
            json!([["prek", "run", "--all-files", "docs", "always"]])
        );
    }
}

#[test]
fn an_enforced_zone_skips_the_hook() {
    let repo = zoned("mode = \"enforce\"\n");
    repo.write("docs/a.md", "new\n");
    commit(&repo);
    let answer = select(&repo, &[]);
    assert_eq!(answer["would_skip"], Value::Null);
    assert_eq!(ids(&answer, "selected"), ["always"]);
    assert_eq!(ids(&answer, "skipped"), ["py", "docs", "push"]);
    assert_eq!(
        answer["command"],
        json!([["prek", "run", "--all-files", "always"]])
    );
}

#[test]
fn a_zone_never_skips_for_an_unmapped_or_needed_path() {
    for path in ["notes.txt", "docs/guide/a.md"] {
        let repo = zoned("mode = \"enforce\"\n");
        repo.write("docs/a.md", "new\n");
        repo.write(path, "new\n");
        commit(&repo);
        let answer = select(&repo, &[]);
        assert_eq!(ids(&answer, "selected"), ["docs", "always"], "{path}");
    }
}

#[test]
fn an_untracked_symlink_clears_no_zoned_hook() {
    let repo = zoned("mode = \"enforce\"\n");
    std::os::unix::fs::symlink("../src/app.py", repo.root().join("docs/link.md")).unwrap();
    let answer = select(&repo, &[]);
    assert_eq!(ids(&answer, "selected"), ["docs", "always"]);
}

#[test]
fn a_cargo_hook_is_narrowed_only_when_select_narrow_names_it() {
    let repo = repo();
    repo.write(
        ".pre-commit-config.yaml",
        "repos:\n  - repo: local\n    hooks:\n      - {id: cargo-test, name: t, language: system, entry: cargo test}\n",
    );
    repo.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    repo.write("crates/core/Cargo.toml", "[package]\nname = \"core\"\n");
    repo.write(
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\n[dependencies]\ncore = { path = \"../core\" }\n",
    );
    repo.git(&["switch", "-q", "main"]);
    commit(&repo);
    repo.git(&["switch", "-q", "-C", "work"]);
    repo.write("crates/core/src/lib.rs", "//! new\n");

    assert_eq!(select(&repo, &[])["narrowed"], Value::Null);

    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[select.narrow]\ncargo = [\"cargo-test\"]\n",
    );
    repo.git(&["add", "dev-flow.toml"]);
    repo.git(&["switch", "-q", "main"]);
    repo.git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-qm",
        "narrow",
    ]);
    repo.git(&["switch", "-q", "-C", "work"]);
    let answer = select(&repo, &[]);
    assert_eq!(
        answer["narrowed"],
        json!([{"id": "cargo-test", "args": ["--package", "app", "--package", "core"]}])
    );
    assert_eq!(
        answer["command"],
        json!([["prek", "run", "--all-files", "cargo-test"]])
    );

    repo.write("Cargo.lock", "");
    assert_eq!(select(&repo, &[])["mode"], "full");
    assert_eq!(select(&repo, &[])["narrowed"], Value::Null);
}

#[test]
fn wrong_usage_exits_2() {
    let repo = repo();
    for args in [
        &["select"][..],
        &["select", "--base", "main", "docs"],
        &["select", "--base", "main", "--stage", "push"],
    ] {
        assert_eq!(repo.run(args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn fail_first_prints_one_call_per_hook_with_the_failed_one_first() {
    let repo = Fixture::empty();
    repo.git(&["config", "user.name", "t"]);
    repo.git(&["config", "user.email", "t@t"]);
    repo.write(
        ".pre-commit-config.yaml",
        "repos:\n  - repo: local\n    hooks:\n      - {id: a, name: a, language: system, entry: x}\n      - \
         {id: b, name: b, language: system, entry: x}\n",
    );
    repo.commit("base", "2030-01-01T00:00:00Z");
    repo.git(&["switch", "-q", "-c", "work"]);
    repo.write("x.txt", "x\n");
    repo.commit("work", "2030-01-02T00:00:00Z");
    let order = |more: &[&str]| select(&repo, more)["command"].clone();
    let plain = order(&[]);
    // without records the order is the config's, in one call
    assert_eq!(order(&["--order", "fail-first"]), plain);

    repo.write(
        ".git/hooks.jsonl",
        "{\"id\":\"a\",\"result\":\"pass\",\"s\":1}\n{\"id\":\"b\",\"result\":\"fail\",\"s\":1}\n",
    );
    let added = repo.run(&[
        "record",
        "add",
        "--tier",
        "landing",
        "--result",
        "fail",
        "--hooks",
        ".git/hooks.jsonl",
    ]);
    assert_eq!(added.status.code(), Some(0), "{added:?}");
    assert_eq!(order(&[]), plain);
    let ranked = order(&["--order", "fail-first"]);
    let last: Vec<&str> = ranked
        .as_array()
        .unwrap()
        .iter()
        .map(|call| call.as_array().unwrap().last().unwrap().as_str().unwrap())
        .collect();
    assert_eq!(last, ["b", "a"]);
}

#[test]
fn editing_one_hook_in_config_selects_only_that_hook() {
    let repo = repo();
    repo.replace(
        ".pre-commit-config.yaml",
        "entry: md",
        "entry: markdownlint",
    );
    commit(&repo);
    let answer = select(&repo, &[]);
    assert_eq!(answer["mode"], "selective");
    assert_eq!(ids(&answer, "selected"), ["docs", "always"]);
    assert_eq!(ids(&answer, "skipped"), ["py", "push"]);
}

#[test]
fn editing_a_top_level_key_in_config_forces_full() {
    let repo = repo();
    repo.replace(
        ".pre-commit-config.yaml",
        "exclude: ^vendor/",
        "exclude: ^generated/",
    );
    commit(&repo);
    let answer = select(&repo, &[]);
    assert_eq!(answer["mode"], "full");
    assert!(
        answer["reason"]
            .as_str()
            .unwrap()
            .contains("hook config top-level key changed")
    );
}

#[test]
fn per_zone_mode_and_extra_inputs_work_end_to_end() {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[select]\nmode = \"shadow\"\n\
         [select.zones.docs]\nneeds = [\"^docs/guide/\"]\nsafe = [\"^docs/\"]\nmode = \"enforce\"\n\
         [select.zones.py]\nneeds = [\"^src/\"]\nextra-inputs = ['^docs/schema\\.md$']\n",
    );
    repo.commit("zones", "2030-01-01T01:00:00Z");
    repo.git(&["switch", "-q", "-C", "work"]);
    repo.write("docs/schema.md", "schema\n");
    commit(&repo);
    let answer = select(&repo, &[]);
    assert_eq!(answer["mode"], "selective");
    assert_eq!(answer["would_skip"], Value::Null);
    assert_eq!(ids(&answer, "selected"), ["py", "always"]);
    assert_eq!(ids(&answer, "skipped"), ["docs", "push"]);
    assert_eq!(answer["zone_modes"]["docs"], "enforce");
    assert_eq!(answer["zone_modes"]["py"], "shadow");
}

#[test]
fn zone_refs_resolve_from_structure_yaml_and_fail_open_when_missing() {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[select]\nmode = \"enforce\"\n\
         [select.zones.docs]\nneeds = [\"zone:docs\"]\nsafe = [\"zone:src\"]\n",
    );
    repo.write(
        "structure.yaml",
        "zones:\n  src:\n    owner: team\n    paths: ['^src/', '^docs/generated/']\n  docs:\n    paths: ['^docs/']\n",
    );
    repo.commit("zone-file", "2030-01-01T01:00:00Z");
    repo.git(&["switch", "-q", "-C", "work"]);
    repo.write("docs/generated/api.md", "api\n");
    commit(&repo);

    // The hook's `files` filter takes the path, but the first matching zone is `src`, which is safe: skipped.
    let answer = select(&repo, &[]);
    assert_eq!(answer["mode"], "selective");
    assert!(
        ids(&answer, "skipped").iter().any(|id| id == "docs"),
        "{answer}"
    );

    // Without the zone file the reference cannot be resolved: the hook runs.
    std::fs::remove_file(repo.root().join("structure.yaml")).unwrap();
    let answer = select(&repo, &[]);
    assert!(
        ids(&answer, "selected").iter().any(|id| id == "docs"),
        "{answer}"
    );
}

#[test]
fn a_zone_without_a_max_age_does_not_take_the_one_of_another_zone() {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    // `nightly` has no `[periodic.nightly]`, so only the `py` zone says how old a pass may be
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[select]\nmode = \"enforce\"\n\
         [select.zones.docs]\nneeds = [\"^docs/guide/\"]\nsafe = [\"^docs/\"]\nrequires-periodic = \"nightly\"\n\
         [select.zones.py]\nneeds = [\"^src/\"]\nrequires-periodic = \"nightly\"\nmax-age = 1000000000\n",
    );
    repo.commit("zones", "2030-01-01T01:00:00Z");
    let base = repo.git_out(&["rev-parse", "HEAD"]);
    let line = format!(
        "{{\"schema\":\"tier-record/1\",\"commit\":\"{base}\",\"tree\":\"t\",\"tier\":\"nightly\",\
         \"result\":\"pass\",\"ts\":\"2020-01-01T00:00:00Z\",\"machine\":\"host-a\",\"deferred\":[],\
         \"hooks\":[{{\"id\":\"docs\",\"result\":\"pass\"}}]}}"
    );
    repo.git(&[
        "notes",
        "--ref=refs/notes/tierline",
        "add",
        "-m",
        &line,
        "HEAD",
    ]);
    repo.git(&["switch", "-q", "-C", "work"]);
    repo.write("docs/a.md", "new\n");
    commit(&repo);
    let done = repo.run_with(&["select", "--base", "main"], &[("HOSTNAME", "host-a")]);
    let answer: Value = serde_json::from_slice(&done.stdout).unwrap();
    assert_eq!(ids(&answer, "selected"), ["docs", "always"], "{answer}");
}

/// Zones `docs` and `py` on one periodic tier, each with its own `max-age`, and a pass of `docs` from 2020 on the
/// base, in the notes ref `notes`; then a change under `docs/`.
fn periodic_repo(docs_age: u32, py_age: u32, notes: &str) -> Fixture {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    repo.write(
        "dev-flow.toml",
        &format!(
            "kind = \"tool\"\n[select]\nmode = \"enforce\"\n\
             [select.zones.docs]\nneeds = [\"^docs/guide/\"]\nsafe = [\"^docs/\"]\n\
             requires-periodic = \"nightly\"\nmax-age = {docs_age}\n\
             [select.zones.py]\nneeds = [\"^src/\"]\nrequires-periodic = \"nightly\"\nmax-age = {py_age}\n"
        ),
    );
    repo.commit("zones", "2030-01-01T01:00:00Z");
    let base = repo.git_out(&["rev-parse", "HEAD"]);
    let line = format!(
        "{{\"schema\":\"tier-record/1\",\"commit\":\"{base}\",\"tree\":\"t\",\"tier\":\"nightly\",\
         \"result\":\"pass\",\"ts\":\"2020-01-01T00:00:00Z\",\"machine\":\"host-a\",\"deferred\":[],\
         \"hooks\":[{{\"id\":\"docs\",\"result\":\"pass\"}}]}}"
    );
    repo.git(&[
        "notes",
        &format!("--ref={notes}"),
        "add",
        "-m",
        &line,
        "HEAD",
    ]);
    repo.git(&["switch", "-q", "-C", "work"]);
    repo.write("docs/a.md", "new\n");
    commit(&repo);
    repo
}

#[test]
fn each_zone_judges_a_periodic_pass_by_its_own_max_age() {
    let repo = periodic_repo(1_000_000_000, 1, "refs/notes/tierline");
    let done = repo.run_with(&["select", "--base", "main"], &[("HOSTNAME", "host-a")]);
    let answer: Value = serde_json::from_slice(&done.stdout).unwrap();
    assert_eq!(ids(&answer, "selected"), ["always"], "{answer}");
}

#[test]
fn a_run_reads_periodic_passes_from_the_notes_ref_it_was_given() {
    let repo = periodic_repo(1_000_000_000, 1, "refs/notes/custom");
    let args = [
        "run",
        "--tier",
        "landing",
        "--base",
        "main",
        "--ref",
        "refs/notes/custom",
        "--dry-run",
    ];
    let done = repo.run_with(&args, &[("HOSTNAME", "host-a")]);
    let answer: Value = serde_json::from_slice(&done.stdout).unwrap();
    let deferred = answer["deferred"].as_array().unwrap();
    assert!(deferred.contains(&json!("docs")), "{done:?}");
}
