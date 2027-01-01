//! `tierline check`: one broken fixture per rule, with the line it prints.

#![cfg(unix)]

mod common;

use std::time::{Duration, Instant};

use common::{AGENTS, CI_PATH, CONFIG_PATH, FLOW, Fixture, MODEL_PATH, lines};

const LATER: &str = "2030-02-01T10:00:00Z";

#[test]
fn the_good_repo_passes_every_rule() {
    let repo = Fixture::good();
    repo.passes();
    let done = repo.run(&[
        "check",
        "--json",
        "--base",
        "HEAD",
        "--required",
        "dev-flow",
        "--latest",
        "0.1.0",
    ]);
    let found = lines(&done.stdout);
    let rules = [
        "agents",
        "tiers",
        "release",
        "changelog",
        "diagram",
        "ci",
        "no-vendored",
        "wiring",
        "pins-fresh",
        "skip-no-reason",
        "skip-unused",
    ];
    assert_eq!(found.len(), rules.len(), "{found:#?}");
    for (line, rule) in found.iter().zip(rules) {
        assert!(
            line.starts_with(&format!(
                r#"{{"schema_version":1,"rule":"{rule}","state":"ok","#
            )),
            "{line}"
        );
    }
}

#[test]
fn a_skipped_rule_does_not_fail_but_still_shows_and_a_wrong_name_is_refused() {
    const BEHIND: &str = ".pre-commit-config.yaml pins 0.1.0, latest is 0.2.0";
    let repo = Fixture::good();
    let skipped = ["check", "--latest", "0.2.0", "--skip", "pins-fresh=held"];
    let done = repo.run(&skipped);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    let line = format!("skipped (--skip) dev-flow pins-fresh: fail: behind: minor: {BEHIND}");
    assert!(err.contains(&line), "{err}");
    let done = repo.run(&[&skipped[..], &["--json"]].concat());
    let out = String::from_utf8_lossy(&done.stdout);
    let record = format!(
        r#""rule":"pins-fresh","state":"fail","message":"behind: minor: {BEHIND}","suppression":{{"who":"--skip","why":"held"}}"#
    );
    assert!(out.contains(&record), "{out}");
    let done = repo.run(&[&skipped[..], &["--format", "ommascore"]].concat());
    let out = String::from_utf8_lossy(&done.stdout);
    let record = lines(&done.stdout)
        .into_iter()
        .find(|line| line.contains("dev-flow-pins-fresh"))
        .unwrap_or_default();
    assert!(
        record.contains(r#""outcome":"fail""#)
            && record.contains(r#""suppression":{"who":"--skip","why":"held"}"#),
        "{out}"
    );
    let done = repo.run(&["check", "--skip", "nope"]);
    assert_eq!(done.status.code(), Some(2), "{done:?}");
}

#[test]
fn pins_behind_the_latest_version_fail() {
    let repo = Fixture::good();
    let done = repo.run(&["check", "--latest", "0.2.0"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    assert_eq!(
        lines(&done.stdout),
        [
            "dev-flow pins-fresh: behind: minor: .pre-commit-config.yaml pins 0.1.0, latest is 0.2.0",
            "dev-flow pins-fresh: behind: minor: dev-flow.toml pins 0.1.0, latest is 0.2.0",
        ]
    );
    let done = repo.run(&["check", "--latest", "1.0.0", "--warn"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let done = repo.run(&["check", "--latest", "newest"]);
    assert_eq!(done.status.code(), Some(2), "{done:?}");
    let done = repo.run(&["check", "--json"]);
    assert!(
        String::from_utf8_lossy(&done.stdout).contains(r#""rule":"pins-fresh","state":"n.a.""#),
        "{done:?}"
    );
}

#[test]
fn agents_needs_a_kind_and_the_link() {
    let repo = Fixture::good();
    repo.write("dev-flow.toml", "kind = \"app\"\n");
    repo.fails_with("dev-flow agents: dev-flow.toml: kind must be one of ");
    repo.write("dev-flow.toml", "kind =\n");
    repo.fails_with("dev-flow agents: dev-flow.toml cannot be read: ");
    repo.write(
        "dev-flow.toml",
        "kind = \"web-app\"\n[placement.lint]\nspeed = 1\n",
    );
    repo.fails_with("dev-flow agents: dev-flow.toml: placement.lint has unknown keys: speed");

    std::fs::remove_file(repo.root().join("dev-flow.toml")).unwrap();
    repo.replace("AGENTS.md", "dev-flow: web-app", "");
    repo.fails_with(
        "dev-flow agents: AGENTS.md does not name the repo kind (a line `dev-flow: <kind>`)",
    );
    repo.write("AGENTS.md", &AGENTS.replace("web-app", "app"));
    repo.fails_with("dev-flow agents: unknown kind `app` (one of desktop-app, ");
    repo.write("AGENTS.md", &AGENTS.replace("(docs/dev-flow.md)", "(x)"));
    repo.fails_with("dev-flow agents: AGENTS.md does not link a dev-flow.md page");
    std::fs::remove_file(repo.root().join("AGENTS.md")).unwrap();
    repo.fails_with("dev-flow agents: no AGENTS.md");
}

#[test]
fn each_tier_names_something_that_exists() {
    let repo = Fixture::good();
    repo.replace("AGENTS.md", "`just smoke`", "`just verify`");
    repo.fails_with(
        "dev-flow tiers: T3 maps to no recipe, hook or workflow that exists (it names `just verify`)",
    );
    repo.write("AGENTS.md", &AGENTS.replace("`just smoke`", "none"));
    repo.passes();
    repo.write("AGENTS.md", &AGENTS.replace("`just q-check`", "none"));
    repo.fails_with(
        "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (its line names nothing in backticks)",
    );
    repo.write(
        "AGENTS.md",
        &AGENTS.replace("T4 nightly: `nightly.yml`.", ""),
    );
    repo.fails_with("dev-flow tiers: T4: AGENTS.md has no T4 line");
}

#[test]
fn the_commit_tier_needs_a_commit_hook() {
    let repo = Fixture::good();
    repo.replace(
        CONFIG_PATH,
        "repos:\n",
        "default_stages: [manual]\nrepos:\n",
    );
    repo.fails_with("dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml");
}

#[test]
fn e2e_is_not_in_the_landing_tier() {
    let repo = Fixture::good();
    repo.replace(
        "justfile",
        "prek run --all-files",
        "prek run --all-files\n    npx playwright test",
    );
    repo.fails_with(
        "dev-flow tiers: heavy e2e is in the landing tier: recipe `q-check` (move it to T3)",
    );

    let repo = Fixture::good();
    repo.replace(CONFIG_PATH, "        files: ^web/\n", "");
    repo.fails_with("heavy e2e is in the landing tier: hook `e2e-changed`");
}

#[test]
fn a_playwright_script_hook_is_an_e2e_run() {
    let hook = |extra: &str| {
        format!(
            "repos:\n  - repo: local\n    hooks:\n      - id: phone-width\n        name: phone width\n        \
             entry: scripts/web/playwright-hook.sh\n        language: system\n{extra}"
        )
    };
    let repo = Fixture::good();
    repo.replace(CONFIG_PATH, "repos:\n", &hook(""));
    repo.fails_with("heavy e2e is in the landing tier: hook `phone-width`");

    let repo = Fixture::good();
    repo.replace(CONFIG_PATH, "repos:\n", &hook("        files: ^web/\n"));
    repo.passes();

    // Installing the browser or linting its config runs no test.
    for command in [
        "playwright install chromium",
        "eslint web/playwright.config.ts",
        "scripts/test_playwright_hook.py",
    ] {
        let repo = Fixture::good();
        repo.replace(
            CONFIG_PATH,
            "repos:\n",
            &hook("").replace("scripts/web/playwright-hook.sh", command),
        );
        repo.passes();
    }
}

#[test]
fn a_deployed_repo_releases_smokes_and_tags() {
    let repo = Fixture::good();
    repo.replace("justfile", "release version:", "ship version:");
    repo.fails_with("dev-flow release: a web-app has no release recipe (`just release`)");

    let repo = Fixture::good();
    repo.replace("justfile", "smoke:", "probe:");
    repo.fails_with("dev-flow release: a web-app has no smoke recipe (`just smoke`)");

    let repo = Fixture::good();
    repo.git(&["tag", "-d", "deploy-1"]);
    repo.fails_with("dev-flow release: a web-app has no deploy-* tag");
}

#[test]
fn a_tagged_repo_has_a_release_that_tags() {
    let repo = Fixture::good();
    repo.write("dev-flow.toml", "kind = \"library\"\ntool = \"0.1.0\"\n");
    repo.git(&["tag", "-d", "deploy-1"]);
    repo.passes();
    repo.replace(
        "justfile",
        "git tag -a deploy-{{ version }} -m x",
        "echo {{ version }}",
    );
    repo.fails_with("dev-flow release: a library has no release recipe that tags vX.Y.Z");
    repo.write("scripts/release.sh", "git tag -a \"v$1\" -m \"$1\"\n");
    repo.replace(
        "justfile",
        "echo {{ version }}",
        "scripts/release.sh {{ version }}",
    );
    repo.passes();
}

#[test]
fn the_changelog_rule_and_entry() {
    let repo = Fixture::good();
    repo.replace(
        "AGENTS.md",
        "User-visible changes get a `changes/` fragment.",
        "",
    );
    repo.fails_with("dev-flow changelog: AGENTS.md has no changelog rule");

    let repo = Fixture::good();
    repo.write("src/main.py", "x\n");
    repo.write("src/main.test.ts", "x\n");
    repo.commit("change", LATER);
    let base = ["check", "--base", "HEAD~1", "--required", "dev-flow"];
    let done = repo.run(&base);
    let found = lines(&done.stdout);
    assert!(
        found.iter().any(|line| line.starts_with(
            "dev-flow changelog: a user-visible change (src/main.py) has no changelog entry"
        )),
        "{found:#?}"
    );
    repo.commit("changelog: prints one", LATER);
    let found = lines(
        &repo
            .run(&["check", "--base", "HEAD~2", "--required", "dev-flow"])
            .stdout,
    );
    assert!(
        !found.iter().any(|line| line.contains("changelog")),
        "{found:#?}"
    );
}

#[test]
fn a_fragment_is_a_changelog_entry() {
    let repo = Fixture::good();
    repo.write("src/main.py", "x\n");
    repo.write("changes/1.md", "added\n");
    repo.commit("change", LATER);
    let found = lines(
        &repo
            .run(&["check", "--base", "HEAD~1", "--required", "dev-flow"])
            .stdout,
    );
    assert!(
        !found.iter().any(|line| line.contains("changelog")),
        "{found:#?}"
    );
}

#[test]
fn the_model_exists_passes_and_is_current() {
    let repo = Fixture::good();
    repo.atlas(1);
    repo.fails_with("dev-flow diagram: `atlas check docs/architecture/dev-flow` fails");
    repo.atlas(0);
    repo.replace(CI_PATH, "    steps:\n", "    steps:\n      - run: echo\n");
    repo.commit("ci", LATER);
    repo.fails_with(
        "dev-flow diagram: docs/architecture/dev-flow is older than .github/workflows \
         (changed 2030-02-01 10:00 UTC)",
    );
    std::fs::remove_file(repo.root().join(MODEL_PATH)).unwrap();
    repo.fails_with("dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml");
}

const SHA_A: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";
const SHA_B: &str = "9000827ccba6bdab643e8b6fd33ac0654aef8333";

/// The good repo with every kind of pin, and a model committed after them.
fn pinned() -> Fixture {
    let repo = Fixture::good();
    repo.replace(
        CONFIG_PATH,
        "repos:\n",
        "repos:\n  - repo: https://example.invalid/hooks\n    rev: v1.2.3-1\n    hooks:\n      - id: fmt\n        \
         additional_dependencies:\n          - 'ruff==0.1.0'\n          - prettier@3.0.0\n",
    );
    repo.replace(
        CI_PATH,
        "    steps:\n",
        &format!("    steps:\n      - uses: actions/checkout@{SHA_A} # v7.0.1\n"),
    );
    repo.write(MODEL_PATH, "atlas: 0\n# pinned\n");
    repo.commit("pins", "2030-01-02T00:00:00Z");
    repo.passes();
    repo
}

#[test]
fn a_pin_only_commit_leaves_the_model_current() {
    let repo = pinned();
    repo.replace(
        CI_PATH,
        &format!("{SHA_A} # v7.0.1"),
        &format!("{SHA_B} # v8.0.2"),
    );
    repo.replace(CONFIG_PATH, "rev: v1.2.3-1", "rev: v1.3.0");
    repo.replace(CONFIG_PATH, "ruff==0.1.0", "ruff==0.2.0");
    repo.replace(CONFIG_PATH, "prettier@3.0.0", "prettier@3.1.0");
    repo.replace(CONFIG_PATH, "tierline==0.1.0", "tierline==0.1.1");
    repo.replace("dev-flow.toml", "0.1.0", "0.1.1");
    repo.commit("bump", LATER);
    repo.passes();
}

#[test]
fn a_version_move_in_a_run_line_leaves_the_model_current() {
    let repo = pinned();
    repo.replace(
        CI_PATH,
        "    steps:\n",
        "    steps:\n      - run: pipx run --spec tool==0.3.1 tool check .\n",
    );
    repo.write(MODEL_PATH, "atlas: 0\n# with run\n");
    repo.commit("run", "2030-01-03T00:00:00Z");
    repo.replace(CI_PATH, "tool==0.3.1", "tool==0.3.2");
    repo.commit("bump", LATER);
    repo.passes();
}

#[test]
fn a_flow_change_beside_a_pin_change_still_fails() {
    let failing = [
        (CI_PATH, "    steps:\n", "    steps:\n      - run: echo\n"),
        (CI_PATH, "actions/checkout@", "other/checkout@"),
        (CI_PATH, "prek run dev-flow", "prek run lint"),
        (CI_PATH, "  check:\n", "  more:\n    steps: []\n  check:\n"),
        (CI_PATH, SHA_A, "main"),
        (CONFIG_PATH, "id: lint", "id: lint2"),
        (CONFIG_PATH, "entry: 'true'", "entry: 'false'"),
        (CONFIG_PATH, "ruff==0.1.0", "black==0.1.0"),
        (CONFIG_PATH, "          - prettier@3.0.0\n", ""),
        (CONFIG_PATH, "rev: v1.2.3-1", "rev: main"),
        (
            CONFIG_PATH,
            "files: ^web/",
            "files: ^web2/\n        args: [--x=1.0]",
        ),
    ];
    for (path, from, to) in failing {
        let repo = pinned();
        repo.replace(path, from, to);
        repo.commit("change", LATER);
        let (found, _) = repo.check();
        assert!(
            found.iter().any(|line| line.contains("is older than")),
            "{path}: {from:?} -> {to:?}: {found:#?}"
        );
    }
}

#[test]
fn a_pin_commit_does_not_hide_an_earlier_flow_change() {
    let repo = pinned();
    repo.replace(CI_PATH, "    steps:\n", "    steps:\n      - run: echo\n");
    repo.commit("flow", "2030-01-03T00:00:00Z");
    repo.replace(CI_PATH, SHA_A, SHA_B);
    repo.commit("bump", LATER);
    repo.fails_with("is older than .github/workflows (changed 2030-01-03 00:00 UTC)");
}

#[test]
fn a_rename_or_a_comment_leaves_the_model_current() {
    let repo = pinned();
    repo.replace(CI_PATH, "name: ci", "name: ci2 # renamed");
    repo.commit("rename", LATER);
    repo.passes();
}

#[test]
fn a_new_workflow_is_a_flow_change() {
    let repo = pinned();
    repo.write(".github/workflows/extra.yml", "on: [push]\njobs: {}\n");
    repo.commit("extra", LATER);
    repo.fails_with("is older than .github/workflows");
}

#[test]
fn a_staged_workflow_change_without_the_model_fails_before_the_commit() {
    let repo = pinned();
    repo.replace(CI_PATH, "    steps:\n", "    steps:\n      - run: echo\n");
    repo.git(&["add", CI_PATH]);
    repo.fails_with("is older than the staged change of .github/workflows/");
}

#[test]
fn a_staged_model_change_satisfies_the_age_rule() {
    let repo = pinned();
    repo.replace(CI_PATH, "    steps:\n", "    steps:\n      - run: echo\n");
    repo.commit("flow", LATER);
    repo.write(MODEL_PATH, "atlas: 0\n# new\n");
    repo.fails_with("is older than");
    repo.git(&["add", MODEL_PATH]);
    repo.passes();
}

#[test]
fn the_index_of_the_running_commit_is_read() {
    let repo = pinned();
    repo.replace(CI_PATH, "    steps:\n", "    steps:\n      - run: echo\n");
    repo.commit("flow", LATER);
    repo.write(MODEL_PATH, "atlas: 0\n# new\n");
    // `git commit -a` hands its hooks a temporary index in GIT_INDEX_FILE
    let index = repo.root().join(".git/next-index");
    std::fs::copy(repo.root().join(".git/index"), &index).unwrap();
    repo.git_index(&index, &["add", MODEL_PATH]);
    let args = ["check", "--base", "HEAD", "--required", "dev-flow"];
    let done = repo
        .command(&args)
        .env("GIT_INDEX_FILE", &index)
        .output()
        .unwrap();
    assert_eq!(lines(&done.stdout), Vec::<String>::new());

    // an index outside this repository is not its index
    let foreign = repo.root().join("../foreign-index");
    std::fs::rename(&index, &foreign).unwrap();
    let done = repo
        .command(&args)
        .env("GIT_INDEX_FILE", &foreign)
        .output()
        .unwrap();
    assert_eq!(done.status.code(), Some(1));
}

#[test]
fn a_named_hook_replaces_the_age_rule() {
    let repo = Fixture::good();
    repo.write(
        "dev-flow.toml",
        &format!("{FLOW}[diagram]\ncurrent-by = \"lint\"\n"),
    );
    repo.replace(
        CI_PATH,
        "--all-files\n",
        "--all-files\n      - run: echo changed\n",
    );
    repo.commit("ci", LATER);
    repo.passes();
    // the changed step makes the model old by its date, which only the named hook sets aside
    repo.replace(
        "dev-flow.toml",
        "current-by = \"lint\"",
        "current-by = \"\"",
    );
    repo.commit("by age", LATER);
    repo.fails_with("is older than .github/workflows");
    repo.replace(
        "dev-flow.toml",
        "current-by = \"\"",
        "current-by = \"model\"",
    );
    repo.commit("flow", LATER);
    repo.fails_with("dev-flow diagram: `[diagram] current-by` names hook `model`");
}

#[test]
fn without_an_atlas_binary_the_model_is_unknown() {
    let repo = Fixture::good();
    let done = repo
        .command(&["check", "--required", "dev-flow"])
        .env("TIERLINE_ATLAS_BIN", "")
        .output()
        .unwrap();
    assert_eq!(done.status.code(), Some(0));
    let said = lines(&done.stderr);
    let unknown: Vec<&String> = said.iter().filter(|l| l.starts_with("unknown ")).collect();
    assert_eq!(
        unknown,
        ["unknown dev-flow diagram: no atlas binary, the model is not checked"]
    );
}

#[test]
fn strict_exits_2_on_an_unknown_rule_and_changes_nothing_else() {
    let repo = Fixture::good();
    let code = |atlas: Option<&str>, more: &[&str]| {
        let args = [&["check", "--required", "dev-flow"][..], more].concat();
        let mut command = repo.command(&args);
        if let Some(binary) = atlas {
            command.env("TIERLINE_ATLAS_BIN", binary);
        }
        command.output().unwrap().status.code()
    };
    let no_atlas = Some("");
    assert_eq!(code(None, &["--strict"]), Some(0), "nothing is unknown");
    assert_eq!(code(no_atlas, &[]), Some(0), "the default stays");
    assert_eq!(code(no_atlas, &["--strict"]), Some(2));
    assert_eq!(code(no_atlas, &["--strict", "--json"]), Some(2));
    let skipped = ["--strict", "--skip", "diagram=no atlas here"];
    assert_eq!(code(no_atlas, &skipped), Some(0), "a skip with a reason");
    let failing = ["--strict", "--latest", "0.2.0"];
    assert_eq!(code(no_atlas, &failing), Some(1), "a failure comes first");
    assert_eq!(code(None, &["--strict", "--warn"]), Some(2), "wrong usage");
}

#[test]
fn required_checks_are_landing_jobs_and_workflows_are_not_empty() {
    let repo = Fixture::good();
    let found = |args: &[&str]| lines(&repo.run(args).stdout);
    assert_eq!(
        found(&["check", "--required", "gate"]),
        ["dev-flow ci: required check `gate` matches no workflow job"]
    );
    assert_eq!(
        found(&["check", "--required", "full"]),
        ["dev-flow ci: required check `full` is not a job of a landing-tier workflow"]
    );
    assert_eq!(
        found(&["check", "--required", "dev-flow (ubuntu-latest)"]),
        Vec::<String>::new()
    );
    let rules = r#"[{"type":"required_status_checks","parameters":{"required_status_checks":[{"context":"gate"}]}}]"#;
    repo.write(".git/rules.json", rules);
    assert_eq!(
        found(&["check", "--required-file", ".git/rules.json"]),
        ["dev-flow ci: required check `gate` matches no workflow job"]
    );

    std::fs::remove_file(repo.root().join(CI_PATH)).unwrap();
    std::fs::remove_file(repo.root().join(".github/workflows/nightly.yml")).unwrap();
    repo.fails_with("dev-flow ci: .github/workflows is empty in a repo that ships");
}

#[test]
fn vendored_copies_are_refused() {
    for (path, instead) in [
        ("scripts/needs.py", "run this tool"),
        ("scripts/dev_flow_check.py", "run this tool"),
        ("scripts/no_backlog_files.py", "run this tool"),
        (
            "scripts/setup/setup-just.sh",
            "run `uv tool install rust-just`",
        ),
    ] {
        let repo = Fixture::good();
        repo.write(path, "pass\n");
        repo.fails_with(&format!(
            "dev-flow no-vendored: {path} is a vendored copy: remove it and {instead} instead"
        ));
    }
    let repo = Fixture::good();
    repo.write(
        "scripts/other.sh",
        concat!("# Vendored By ", "HQ: do not edit\n"),
    );
    repo.git(&["add", "-A"]);
    repo.fails_with("dev-flow no-vendored: scripts/other.sh carries the ");
}

/// A repo with `setup-just.sh`; its `dev-flow.toml` says that it holds the original.
fn source_repo() -> Fixture {
    let repo = Fixture::good();
    repo.write("scripts/setup/setup-just.sh", "pass\n");
    repo.write(
        "dev-flow.toml",
        &format!("{FLOW}\n[check]\noriginals = [\"scripts/setup/setup-just.sh\"]\n"),
    );
    repo
}

#[test]
fn the_named_original_of_a_script_is_not_a_copy() {
    source_repo().passes();
}

#[test]
fn a_named_original_excuses_no_other_file() {
    let repo = source_repo();
    repo.write("scripts/needs.py", "pass\n");
    repo.fails_with("dev-flow no-vendored: scripts/needs.py is a vendored copy: ");
}

#[test]
fn a_named_original_whose_header_says_copy_is_refused() {
    let repo = source_repo();
    repo.write(
        "scripts/setup/setup-just.sh",
        concat!("# Vendored by ", "HQ: do not edit\n"),
    );
    repo.fails_with("dev-flow no-vendored: scripts/setup/setup-just.sh is a vendored copy: ");
}

#[test]
fn a_named_original_that_is_gone_is_refused() {
    let repo = source_repo();
    std::fs::remove_file(repo.root().join("scripts/setup/setup-just.sh")).unwrap();
    repo.fails_with(
        "dev-flow no-vendored: [check] originals names scripts/setup/setup-just.sh, which is not there",
    );
}

#[test]
fn a_mention_of_the_marker_is_not_a_copy() {
    let marker = concat!("Vendored by ", "HQ");
    let repo = Fixture::good();
    repo.write("docs/design.md", &format!("# {marker}\n"));
    repo.write("scripts/test_it.py", &format!("X = \"# {marker}: x\"\n"));
    repo.write(
        "scripts/late.py",
        &format!("{}# {marker}\n", "x = 1\n".repeat(20)),
    );
    repo.write("scripts/trailing.py", &format!("x = 1  # {marker}\n"));
    repo.git(&["add", "-A"]);
    repo.passes();
    repo.write("config.yaml", &format!("---\n# {marker}\na: 1\n"));
    repo.git(&["add", "-A"]);
    repo.fails_with("dev-flow no-vendored: config.yaml carries the ");
}

#[test]
fn a_crlf_checkout_passes() {
    let repo = Fixture::good();
    repo.write("AGENTS.md", &AGENTS.replace('\n', "\r\n"));
    repo.passes();
    // without dev-flow.toml the kind comes from AGENTS.md; only the version pin is then missing
    std::fs::remove_file(repo.root().join("dev-flow.toml")).unwrap();
    let (found, _) = repo.check();
    assert!(
        found.len() == 1 && found[0].starts_with("dev-flow wiring: "),
        "{found:#?}"
    );
}

#[test]
fn a_hook_run_that_skips_or_only_warns_is_not_wired() {
    let unwired = "dev-flow wiring: no CI job of a landing-tier workflow runs the check";
    for run in [
        "prek run --skip dev-flow --all-files",
        "prek run --skip=dev-flow --all-files",
        "SKIP=dev-flow prek run --all-files",
        "export SKIP=lint,dev-flow\n          prek run --all-files",
        "uvx --from evocaslab-tierline==0.1.0 tierline check --warn",
    ] {
        let repo = Fixture::good();
        let step = format!("|\n          {run}");
        repo.replace(CI_PATH, "prek run dev-flow --all-files", &step);
        repo.fails_with(unwired);
    }
    let repo = Fixture::good();
    repo.replace(
        CI_PATH,
        "- run: prek run dev-flow --all-files",
        "- run: prek run --all-files\n        env:\n          SKIP: dev-flow",
    );
    repo.fails_with(unwired);

    let repo = Fixture::good();
    repo.replace(
        CI_PATH,
        "prek run dev-flow --all-files",
        "SKIP=lint prek run --skip e2e-changed --all-files",
    );
    repo.passes();

    let repo = Fixture::good();
    repo.replace(CONFIG_PATH, "tierline check\n", "tierline check --warn\n");
    repo.fails_with("dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`");
}

#[test]
fn a_run_of_a_gate_tier_in_ci_or_in_the_landing_recipe_is_wired() {
    let step = "prek run dev-flow --all-files";
    let repo = Fixture::good();
    repo.replace(CI_PATH, step, "tierline run --tier landing");
    repo.passes();
    for run in [
        "tierline run --tier push",
        "tierline run --tier landing --dry-run",
    ] {
        let repo = Fixture::good();
        repo.replace(CI_PATH, step, run);
        repo.fails_with("dev-flow wiring: no CI job of a landing-tier workflow runs the check");
    }
    let repo = Fixture::good();
    repo.replace(CI_PATH, step, "true");
    repo.replace(
        "justfile",
        "q-check:\n    prek run --all-files\n",
        "q-check:\n    tierline run . --tier landing\n",
    );
    repo.passes();
}

#[test]
fn yaml_reads_as_python_reads_it() {
    // `always_run: no` is false, so the e2e hook still selects its files
    let repo = Fixture::good();
    repo.replace(
        CONFIG_PATH,
        "files: ^web/\n",
        "files: ^web/\n        always_run: no\n",
    );
    repo.passes();
    // the selection comes through a merge key
    let repo = Fixture::good();
    repo.replace(
        CONFIG_PATH,
        "repos:\n",
        "x-web: &web\n  files: ^web/\nrepos:\n",
    );
    repo.replace(CONFIG_PATH, "        files: ^web/\n", "        <<: *web\n");
    repo.passes();
}

#[test]
fn paths_of_tests_ask_for_no_changelog_entry() {
    let repo = Fixture::good();
    for path in [
        "src/test_x.py",
        "src/tests/x.py",
        "src/test/x.py",
        "src/__tests__/x.js",
        "src/x_spec.rb",
        "src/x.test.ts",
        "src/x.md",
    ] {
        repo.write(path, "x\n");
    }
    repo.commit("tests", LATER);
    let check = |base: &str| {
        lines(
            &repo
                .run(&["check", "--base", base, "--required", "dev-flow"])
                .stdout,
        )
    };
    assert_eq!(check("HEAD~1"), Vec::<String>::new());
    repo.write("src/latest/contest.py", "x\n");
    repo.commit("source", LATER);
    let found = check("HEAD~1");
    assert!(
        found
            .iter()
            .any(|line| line.contains("(src/latest/contest.py)")),
        "{found:#?}"
    );
}

#[test]
fn a_recipe_a_runner_might_share_must_exist() {
    let repo = Fixture::good();
    repo.replace("AGENTS.md", "`just q-check`", "`just repos-ship`");
    repo.fails_with(
        "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just repos-ship`)",
    );
}

#[test]
fn a_stuck_tool_is_unknown_after_its_time_limit() {
    let repo = Fixture::good();
    let path = repo.stuck(&["git", "just", "evocaslab-atlas"]);
    let started = Instant::now();
    let done = repo
        .command(&["check", "--base", "HEAD", "--required", "dev-flow"])
        .env("PATH", path)
        .env(
            "TIERLINE_ATLAS_BIN",
            repo.root().join(".git/stuck/evocaslab-atlas"),
        )
        .env("TIERLINE_TOOL_TIMEOUT", "0.3")
        .output()
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(20));
    let said = lines(&done.stderr);
    for expected in [
        "unknown dev-flow tiers: the justfile cannot be parsed",
        "unknown dev-flow changelog: the diff against HEAD cannot be read",
        "unknown dev-flow diagram: `atlas check` exited 124",
        "unknown dev-flow no-vendored: tracked files cannot be searched",
    ] {
        assert!(
            said.iter().any(|line| line.starts_with(expected)),
            "no {expected:?} in {said:#?}"
        );
    }
}

#[test]
fn wiring_needs_the_pin_the_hook_and_the_ci_job() {
    let repo = Fixture::good();
    repo.write("dev-flow.toml", "kind = \"web-app\"\n");
    repo.fails_with(
        "dev-flow wiring: dev-flow.toml pins no version of this tool (tool = \"X.Y.Z\")",
    );

    let repo = Fixture::good();
    repo.replace(CONFIG_PATH, "tierline==0.1.0", "tierline==0.0.9");
    repo.fails_with(
        "dev-flow wiring: hook `dev-flow` must pin evocaslab-tierline==0.1.0 in additional_dependencies \
         (it pins evocaslab-tierline==0.0.9)",
    );

    let repo = Fixture::good();
    repo.replace(CONFIG_PATH, "entry: tierline check", "entry: 'true'");
    repo.fails_with("dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`");

    let repo = Fixture::good();
    repo.replace(CI_PATH, "prek run dev-flow", "prek run lint");
    repo.fails_with("dev-flow wiring: no CI job of a landing-tier workflow runs the check");

    let repo = Fixture::good();
    repo.replace(
        CI_PATH,
        "prek run dev-flow --all-files",
        "prek run --all-files",
    );
    repo.passes();
    repo.replace(
        CI_PATH,
        "prek run --all-files",
        "uvx --from evocaslab-tierline==0.2.0 tierline check",
    );
    repo.fails_with(
        "dev-flow wiring: ci.yml pins evocaslab-tierline==0.2.0, dev-flow.toml says 0.1.0",
    );
    repo.replace(CI_PATH, "uvx --from evocaslab-tierline==0.2.0 ", "");
    repo.fails_with(
        "dev-flow wiring: ci.yml runs `tierline check` without the pin evocaslab-tierline==0.1.0",
    );
}

#[test]
fn warn_never_fails() {
    let repo = Fixture::good();
    repo.git(&["tag", "-d", "deploy-1"]);
    let args = ["check", "--warn", "--required", "dev-flow"];
    let done = repo.run(&args);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(
        lines(&done.stdout),
        ["warning: dev-flow release: a web-app has no deploy-* tag"]
    );
    let done = repo
        .command(&args)
        .env("GITHUB_ACTIONS", "true")
        .output()
        .unwrap();
    assert_eq!(
        lines(&done.stdout),
        ["::warning::dev-flow release: a web-app has no deploy-* tag"]
    );
}

#[test]
fn the_registry_kind_only_asks_the_release_rules() {
    let repo = Fixture::good();
    std::fs::remove_file(repo.root().join("dev-flow.toml")).unwrap();
    repo.replace("AGENTS.md", "dev-flow: web-app", "");
    repo.git(&["tag", "-d", "deploy-1"]);
    let found = lines(
        &repo
            .run(&[
                "check",
                "--registry-kind",
                "web-app",
                "--required",
                "dev-flow",
            ])
            .stdout,
    );
    assert!(
        found.contains(&"dev-flow release: a web-app has no deploy-* tag".to_owned()),
        "{found:#?}"
    );
}

#[test]
fn an_enforced_zone_needs_a_periodic_tier_that_blocks() {
    let repo = Fixture::good();
    let flow = repo.read("dev-flow.toml");
    let zone = "[select]\nmode = \"enforce\"\n[select.zones.docs]\nneeds = [\"^docs/\"]\n";
    repo.write("dev-flow.toml", &format!("{flow}{zone}"));
    repo.fails_with("dev-flow tiers: [select] enforces a zone of docs");
    let nightly = "[periodic.nightly]\ncommand = \"x\"\ncadence = \"daily\"\nmax-age = 1\nblocks = \"release\"\n";
    repo.write("dev-flow.toml", &format!("{flow}{zone}{nightly}"));
    let (found, _) = repo.check();
    assert!(
        !found.iter().any(|line| line.contains("enforces a zone")),
        "{found:#?}"
    );
}

#[test]
fn a_missing_folder_is_a_usage_error() {
    let repo = Fixture::good();
    let done = repo.run(&["check", "nope"]);
    assert_eq!(done.status.code(), Some(2));
    assert_eq!(lines(&done.stderr), ["tierline: nope is not a folder"]);
}

#[test]
fn zone_refs_require_zone_file_known_zones_and_every_zone_listed() {
    let repo = Fixture::good();
    let flow = repo.read("dev-flow.toml");
    let zones_toml =
        "[select]\n[select.zones.docs]\nneeds = [\"zone:docs\"]\nsafe = [\"zone:rust\"]\n";

    // Missing default structure.yaml fails check.
    repo.write("dev-flow.toml", &format!("{flow}{zones_toml}"));
    repo.fails_with("zone file `structure.yaml` is missing");

    // Present structure.yaml with an unlisted zone (`infra`) fails check.
    repo.write(
        "structure.yaml",
        "zones:\n  docs:\n    paths: ['^docs/']\n  rust:\n    paths: ['^src/']\n  infra:\n    paths: ['^infra/']\n",
    );
    repo.fails_with("[select.zones.docs] leaves zone `infra` unlisted in needs or safe");

    // Unknown zone:<name> fails check.
    repo.write(
        "dev-flow.toml",
        &format!(
            "{flow}[select]\n[select.zones.docs]\nneeds = [\"zone:docs\"]\nsafe = [\"zone:rust\", \"zone:infra\", \"zone:nope\"]\n"
        ),
    );
    repo.fails_with("[select.zones.docs] references unknown zone `zone:nope`");

    // All zones listed passes check.
    repo.write(
        "dev-flow.toml",
        &format!(
            "{flow}[select]\n[select.zones.docs]\nneeds = [\"zone:docs\"]\nsafe = [\"zone:rust\", \"zone:infra\"]\n"
        ),
    );
    repo.passes();

    // Custom zone-file override works.
    repo.write(
        "zones/custom.yaml",
        "zones:\n  docs:\n    paths: ['^docs/']\n",
    );
    repo.write(
        "dev-flow.toml",
        &format!(
            "{flow}[select]\nzone-file = \"zones/custom.yaml\"\n[select.zones.docs]\nneeds = [\"zone:docs\"]\n"
        ),
    );
    repo.passes();

    // Regex-only zone entry is unaffected even when structure.yaml is present with other zones.
    repo.write(
        "dev-flow.toml",
        &format!("{flow}[select]\n[select.zones.docs]\nneeds = [\"^docs/\"]\n"),
    );
    repo.passes();
}

#[test]
fn a_skip_of_the_flow_file_names_the_file() {
    let repo = Fixture::good();
    repo.write(
        "dev-flow.toml",
        &format!(
            "{FLOW}\n[check]\nskip = [{{ rule = \"agents\", reason = \"r\", added = \"2030-01-01\" }}]\n"
        ),
    );
    let done = repo.run(&["check", "--json"]);
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(
        out.contains(
            r#""suppression":{"who":"dev-flow.toml [check] skip","why":"r","added":"2030-01-01","where":"file:dev-flow.toml"}"#
        ),
        "{out}"
    );
}

#[test]
fn a_check_with_every_rule_skipped_is_not_clean() {
    let repo = Fixture::good();
    let skips: Vec<String> = [
        "agents",
        "tiers",
        "release",
        "changelog",
        "diagram",
        "ci",
        "no-vendored",
        "wiring",
        "pins-fresh",
    ]
    .into_iter()
    .map(|rule| format!("{rule}=r"))
    .collect();
    let mut args = vec!["check"];
    args.extend(skips.iter().flat_map(|skip| ["--skip", skip.as_str()]));
    let done = repo.run(&args);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    assert!(err.contains("nothing was checked"), "{err}");
    let done = repo.run(&[&args[..], &["--warn"]].concat());
    assert_eq!(done.status.code(), Some(0), "{done:?}");
}

#[test]
fn a_gate_recipe_that_does_nothing_fails() {
    for body in ["true", ":", "echo ok", "@echo ok && true", "exit 0"] {
        let repo = Fixture::good();
        repo.replace(
            "justfile",
            "q-check:\n    prek run --all-files\n",
            &format!("q-check:\n    {body}\n"),
        );
        repo.fails_with("dev-flow tiers: T2: `just q-check` does nothing");
    }
}

/// A library whose release recipe is `recipe`.
fn library(recipe: &str) -> Fixture {
    let repo = Fixture::good();
    repo.write("dev-flow.toml", &FLOW.replace("web-app", "library"));
    repo.replace("AGENTS.md", "dev-flow: web-app", "dev-flow: library");
    repo.replace(
        "justfile",
        "release version:\n    prek run --all-files\n    git tag -a deploy-{{ version }} -m x\n",
        recipe,
    );
    repo
}

#[test]
fn a_release_that_tags_before_or_without_its_check_fails() {
    const NEVER: &str = "dev-flow release: recipe `release` tags with no check before it";
    const LATE: &str = "dev-flow release: recipe `release` tags before its check";
    library("release version:\n    git tag -a v{{ version }} -m x\n").fails_with(NEVER);
    library("release version:\n    git tag -a v{{ version }} -m x\n    just q-check\n")
        .fails_with(LATE);
    library("release version:\n    git tag -a v{{ version }} -m x\n    echo q-check\n")
        .fails_with(NEVER);
    library("release version:\n    just q-check && git tag -a v{{ version }} -m x\n").passes();
    library("release version: q-check\n    git tag -a v{{ version }} -m x\n").passes();
    let script = library("release version:\n    scripts/release.sh {{ version }}\n");
    script.write(
        "scripts/release.sh",
        "#!/bin/sh\ncat <<EOF\njust q-check\nEOF\ngit tag -a v1 -m x\n",
    );
    script.fails_with(NEVER);
    script.write(
        "scripts/release.sh",
        "#!/bin/sh\nscripts/release/check.sh v1\ngit tag -a v1 -m x\n",
    );
    script.passes();
}

#[test]
fn a_recipe_of_any_name_that_tags_is_judged_where_it_is_started() {
    library("publish:\n    git tag -a v1.0.0 -m x\n")
        .fails_with("dev-flow release: recipe `publish` tags with no check before it");
    // a helper is judged inside the recipe that runs it, not alone
    library("release version: q-check bump\nbump:\n    git tag -a v1.0.0 -m x\n").passes();
    library("release version:\n    just q-check\n    just bump\nbump:\n    git tag -a v1 -m x\n")
        .passes();
}

#[test]
fn a_release_is_not_checked_by_what_only_looks_like_a_check() {
    const NEVER: &str = "dev-flow release: recipe `release` tags with no check before it";
    let tag = "git tag -a v{{ version }} -m x";
    let release = |before: &str| library(&format!("release version:\n    {before}\n    {tag}\n"));
    for before in [
        "just update-latest",
        "just check || true",
        "just q-check || echo failed",
        "# first; just q-check",
    ] {
        release(before).fails_with(NEVER);
    }
    library(&format!(
        "release version: update-latest\n    {tag}\nupdate-latest:\n    echo x\n"
    ))
    .fails_with(NEVER);
    for before in [
        "just q-check || exit 1",
        "just release-checks",
        "cargo clippy -- -D warnings",
        "gh pr checks --watch",
    ] {
        release(before).passes();
    }
    let script = library("release version:\n    scripts/release.sh {{ version }}\n");
    script.write(
        "scripts/release.sh",
        "#!/bin/sh\ncat <<< word\ngit tag -a v1 -m x\n",
    );
    script.fails_with(NEVER);
}

#[test]
fn a_missing_or_invalid_required_file_is_a_usage_error() {
    let repo = Fixture::empty();
    repo.write("broken.json", "{");
    for name in ["absent.json", "broken.json"] {
        let done = repo.run(&["check", "--required-file", name]);
        assert_eq!(done.status.code(), Some(2), "{done:?}");
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(err.contains(name), "{err}");
    }
}

#[test]
fn a_tag_named_by_an_argument_is_a_release() {
    library("release version: q-check\n    git tag {{ version }}\n").passes();
}

#[test]
fn a_zone_file_that_cannot_be_parsed_fails() {
    let repo = Fixture::good();
    let flow = repo.read("dev-flow.toml");
    repo.write(
        "dev-flow.toml",
        &format!("{flow}[select]\n[select.zones.docs]\nneeds = [\"zone:docs\"]\n"),
    );
    for text in ["zones: [", "zones:\n  docs:\n    paths: ['(']\n"] {
        repo.write("structure.yaml", text);
        repo.fails_with("zone file `structure.yaml` is invalid");
    }
}

#[test]
fn a_recipe_started_by_part_of_a_line_runs_before_the_rest_of_it() {
    const LATE: &str = "dev-flow release: recipe `release` tags before its check";
    let tag = "git tag -a v1 -m x";
    library(&format!(
        "release version:\n    just preflight && {tag}\npreflight:\n    just q-check\n"
    ))
    .passes();
    library(&format!(
        "release version:\n    just bump && just q-check\nbump:\n    {tag}\n"
    ))
    .fails_with(LATE);
}

#[test]
fn a_dependency_inside_a_module_is_followed() {
    let repo = library("mod m\n");
    repo.write("m.just", "release: bump\nbump:\n    git tag -a v1 -m x\n");
    repo.fails_with("dev-flow release: recipe `m::release` tags with no check before it");
}

#[test]
fn a_heredoc_mark_in_a_comment_or_in_python_hides_nothing() {
    const NEVER: &str = "dev-flow release: recipe `release` tags with no check before it";
    let script = library("release version:\n    scripts/release.sh {{ version }}\n");
    script.write(
        "scripts/release.sh",
        "#!/bin/sh\n# see <<EOF\necho x # or <<END\ngit tag -a v1 -m x\n",
    );
    script.fails_with(NEVER);
    let script = library("release version:\n    scripts/release.py {{ version }}\n");
    script.write(
        "scripts/release.py",
        "mask = 1 <<width\nrun([\"git\", \"tag\", \"-a\", version])\n",
    );
    script.fails_with(NEVER);
}
