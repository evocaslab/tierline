//! `tierline init`: a blank repo passes `check` afterwards, and nothing that is there is changed.

#![cfg(unix)]

mod common;

use common::{CONFIG_PATH, Fixture, lines};

#[test]
fn a_blank_repo_passes_check_before_and_after_its_first_commit() {
    for kind in ["tool", "library", "desktop-app", "notes"] {
        let repo = Fixture::empty();
        let done = repo.run(&["init", "--kind", kind]);
        assert_eq!(done.status.code(), Some(0), "{done:?}");
        assert!(
            repo.read("justfile")
                .contains("q-check:\n    tierline run --tier landing\n\n"),
            "{kind}"
        );

        let done = repo.run(&["check"]);
        assert_eq!(lines(&done.stdout), Vec::<String>::new(), "{kind}");
        assert_eq!(done.status.code(), Some(0));

        repo.commit("init", "2030-01-01T00:00:00Z");
        repo.passes();
        let done = repo.run(&["check"]);
        let said = lines(&done.stderr);
        let unknown: Vec<&String> = said.iter().filter(|l| l.starts_with("unknown ")).collect();
        assert_eq!(
            unknown,
            [
                "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
            ],
            "{kind}"
        );
    }
}

#[test]
fn the_pins_are_the_version_of_the_binary() {
    let repo = Fixture::empty();
    repo.run(&["init"]);
    let version = env!("CARGO_PKG_VERSION");
    let pin = format!("evocaslab-tierline=={version}");
    assert!(repo.read(CONFIG_PATH).contains(&pin));
    assert!(
        repo.read(".github/workflows/dev-flow.yml")
            .contains(&format!("{pin} tierline check"))
    );
    assert!(
        repo.read("dev-flow.toml")
            .contains(&format!("tool = \"{version}\""))
    );
}

#[test]
fn a_file_that_is_there_stops_it_before_anything_is_written() {
    for taken in ["justfile", "Justfile", "AGENTS.md", "docs"] {
        let repo = Fixture::empty();
        repo.write(taken, "mine\n");
        let done = repo.run(&["init"]);
        assert_eq!(done.status.code(), Some(1), "{taken}: {done:?}");
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(said.contains(taken));
        assert!(said.contains("copy what is missing"), "{said}");
        assert_eq!(repo.read(taken), "mine\n");
        assert!(!repo.root().join("dev-flow.toml").exists(), "{taken}");
    }
}

#[test]
fn it_wants_the_root_of_a_git_repo_and_a_kind_it_can_set_up() {
    let repo = Fixture::empty();
    std::fs::create_dir_all(repo.root().join("sub")).unwrap();
    for args in [
        &["init", "sub"][..],
        &["init", "missing"],
        &["init", "--kind", "web-app"],
    ] {
        assert_eq!(repo.run(args).status.code(), Some(2), "{args:?}");
    }
    assert!(!repo.root().join("sub/dev-flow.toml").exists());

    // In a subfolder `git init` would be the wrong advice.
    let said = String::from_utf8_lossy(&repo.run(&["init", "sub"]).stderr).into_owned();
    assert!(said.contains("is not its root"), "{said}");
    assert!(!said.contains("git init"), "{said}");
}

#[test]
fn standard_profile_creates_minimal_house_free_setup_and_passes_check() {
    for kind in ["tool", "library", "desktop-app", "notes"] {
        let repo = Fixture::empty();
        let done = repo.run(&["init", "--kind", kind, "--profile", "standard"]);
        assert_eq!(done.status.code(), Some(0), "{done:?}");
        let flow = repo.read("dev-flow.toml");
        assert!(
            flow.contains("{ rule = \"agents\", reason = ")
                && flow.contains("{ rule = \"diagram\", reason = "),
            "{kind}"
        );
        let agents = repo.read("AGENTS.md");
        assert!(!agents.contains("dev-flow:"), "{kind}");
        assert!(!agents.contains("docs/dev-flow.md"), "{kind}");
        assert!(!repo.root().join("docs").exists(), "{kind}");

        let done = repo.run(&["check"]);
        assert_eq!(lines(&done.stdout), Vec::<String>::new(), "{kind}");
        assert_eq!(done.status.code(), Some(0));

        repo.commit("init", "2030-01-01T00:00:00Z");
        repo.passes();
        let done = repo.run(&["check"]);
        let (skipped, rest): (Vec<String>, Vec<String>) = lines(&done.stderr)
            .into_iter()
            .partition(|line| line.starts_with("skipped (dev-flow.toml [check] skip) "));
        assert_eq!(skipped.len(), 2, "{kind}: {skipped:?}");
        let unknown: Vec<&String> = rest.iter().filter(|l| l.starts_with("unknown ")).collect();
        assert_eq!(
            unknown,
            [
                "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
            ],
            "{kind}"
        );
    }
}

#[test]
fn evocaslab_profile_preserves_existing_behaviour() {
    let repo = Fixture::empty();
    let done = repo.run(&["init", "--profile", "evocaslab"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    assert!(repo.root().join("docs/dev-flow.md").is_file());
    assert!(
        repo.root()
            .join("docs/architecture/dev-flow/atlas.yaml")
            .is_file()
    );
    let agents = repo.read("AGENTS.md");
    assert!(agents.contains("dev-flow: tool"));
    assert!(agents.contains("docs/dev-flow.md"));
    assert!(!repo.read("dev-flow.toml").contains("[check]"));

    repo.commit("init", "2030-01-01T00:00:00Z");
    repo.passes();
}

#[test]
fn invalid_profile_is_rejected() {
    let repo = Fixture::empty();
    assert_eq!(
        repo.run(&["init", "--profile", "other"]).status.code(),
        Some(2)
    );
}

#[test]
fn flow_check_skip_merges_with_cli_skip() {
    let repo = Fixture::good();
    std::fs::remove_file(repo.root().join(common::MODEL_PATH)).unwrap();
    repo.write(
        "dev-flow.toml",
        "kind = \"web-app\"\ntool = \"0.1.0\"\n[check]\nskip = [{ rule = \"diagram\", reason = \"no model yet\" }]\n",
    );
    repo.passes();

    // CLI --skip still merges with [check] skip when another rule fails.
    // The kind is also named by `dev-flow.toml`, so drop the link to the flow page instead.
    repo.replace("AGENTS.md", "docs/dev-flow.md", "docs/flow");
    repo.fails_with("dev-flow agents:");
    let done = repo.run(&[
        "check",
        "--base",
        "HEAD",
        "--required",
        "dev-flow",
        "--skip",
        "agents=the link moved",
    ]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    assert_eq!(lines(&done.stdout), Vec::<String>::new());
}
