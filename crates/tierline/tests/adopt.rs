//! Adoption previews, preserves existing YAML and produces a checkable flow.

#![cfg(unix)]

mod common;

use common::{CI, CI_PATH, CONFIG_PATH, Fixture};

const HOOKS: &str = "default_stages: [pre-push]
repos: # keep this comment
  - repo: local
    hooks:
      - id: lint
        name: lint
        language: system
        entry: cargo fmt --check
        stages: [pre-commit]
      - id: test
        name: test
        language: system
        entry: cargo test
# no final newline";

#[test]
fn preview_then_append_passes_check() {
    let repo = Fixture::empty();
    repo.write(CONFIG_PATH, HOOKS);
    repo.write("Justfile", "import 'checks.just'\n");
    repo.write(
        "checks.just",
        "gate:\n    cargo test\nci: gate\nrelease version: gate\n    git tag v{{version}}\n",
    );
    repo.write(CI_PATH, CI);
    repo.write(
        "AGENTS.md",
        &include_str!("../src/init/agents.standard.md").replace("q-check", "gate"),
    );

    let preview = repo.run(&["adopt"]);
    assert!(preview.status.success(), "{preview:?}");
    assert_eq!(preview.stdout, repo.run(&["adopt", "--dry-run"]).stdout);
    let text = String::from_utf8_lossy(&preview.stdout);
    assert!(text.contains("T0: existing commit-stage hooks: 1"));
    assert!(text.contains("T2 = \"just gate\""));
    assert!(text.contains("id: dev-flow"));
    assert_eq!(repo.read(CONFIG_PATH), HOOKS);
    assert!(!repo.root().join("dev-flow.toml").exists());

    let done = repo.run(&["adopt", "--write"]);
    assert!(done.status.success(), "{done:?}");
    let config = repo.read(CONFIG_PATH);
    assert!(config.starts_with(&format!("{HOOKS}\n  - repo: local\n")));
    let flow = repo.read("dev-flow.toml");
    assert!(flow.contains("T0 = \"git commit\""));
    assert!(flow.contains("T2 = \"just gate\""));
    repo.commit("adopt", "2030-01-01T00:00:00Z");
    repo.passes();

    assert_eq!(repo.run(&["adopt", "--write"]).status.code(), Some(1));
    assert_eq!(repo.read(CONFIG_PATH), config);
    assert_eq!(repo.read("dev-flow.toml"), flow);
}

#[test]
fn unsafe_layout_only_prints_the_item_and_still_writes_the_flow() {
    for config in [
        format!("{HOOKS}\nfail_fast: true\n"),
        format!("{HOOKS}\n...\n"),
        "repos: []\n".to_owned(),
    ] {
        let repo = Fixture::empty();
        let path = ".pre-commit-config.yml";
        repo.write(path, &config);
        repo.write("justfile", "check:\n    cargo test\nq-check: check\n");
        let done = repo.run(&["adopt", "--write"]);
        assert!(done.status.success(), "{done:?}");
        let text = String::from_utf8_lossy(&done.stdout);
        assert!(text.contains("- repo: local"));
        assert!(text.contains("id: dev-flow"));
        assert_eq!(repo.read(path), config);
        assert!(!repo.root().join(CONFIG_PATH).exists());
        assert!(repo.read("dev-flow.toml").contains("T2 = \"just q-check\""));
    }
}

#[test]
fn missing_landing_recipe_and_push_only_hooks_are_not_guessed() {
    let repo = Fixture::empty();
    repo.write(CONFIG_PATH, &HOOKS.replace("stages: [pre-commit]", ""));
    repo.write("justfile", "test:\n    cargo test\n");
    let done = repo.run(&["adopt", "--write"]);
    assert!(done.status.success(), "{done:?}");
    assert!(String::from_utf8_lossy(&done.stdout).contains("T2: no"));
    let flow = repo.read("dev-flow.toml");
    assert!(!flow.contains("T2 ="));
    assert!(flow.contains("T0 = \"none\""));
    assert!(repo.read(CONFIG_PATH).contains("stages: [pre-commit]"));
}

#[test]
fn unindented_repos_keep_their_indentation() {
    let repo = Fixture::empty();
    let config = "repos:\n- repo: local\n  hooks: [{id: lint}]\n";
    repo.write(CONFIG_PATH, config);
    let done = repo.run(&["adopt", "--write"]);
    assert!(done.status.success(), "{done:?}");
    let after = repo.read(CONFIG_PATH);
    assert!(after.starts_with(&format!("{config}- repo: local\n  hooks:\n")));
}

#[test]
fn existing_checker_is_not_duplicated() {
    for recipe in ["check", "ci"] {
        let repo = Fixture::empty();
        let config = HOOKS.replace("id: lint", "id: dev-flow");
        repo.write(CONFIG_PATH, &config);
        repo.write("justfile", &format!("{recipe}:\n    cargo test\n"));
        let done = repo.run(&["adopt", "--write"]);
        assert!(done.status.success(), "{done:?}");
        assert_eq!(repo.read(CONFIG_PATH), config);
        let flow = repo.read("dev-flow.toml");
        assert!(flow.contains(&format!("T2 = \"just {recipe}\"")));
    }
}

#[test]
fn adopt_refuses_missing_or_broken_hooks() {
    for (hooks, message) in [
        (None, "no pre-commit configuration found"),
        (Some("repos: ["), "cannot parse hooks"),
    ] {
        let repo = Fixture::empty();
        if let Some(text) = hooks {
            repo.write(CONFIG_PATH, text);
        }
        let done = repo.run(&["adopt", "--write"]);
        assert_eq!(done.status.code(), Some(1), "{done:?}");
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(err.contains(message), "{err}");
        assert!(!repo.root().join("dev-flow.toml").exists());
    }
}

#[test]
fn a_justfile_that_cannot_be_parsed_writes_nothing() {
    let repo = Fixture::empty();
    repo.write(CONFIG_PATH, HOOKS);
    repo.write("justfile", "gate:\n    echo {{\n");
    let done = repo.run(&["adopt", "--write"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    assert_eq!(repo.read(CONFIG_PATH), HOOKS);
    assert!(!repo.root().join("dev-flow.toml").exists());
}
