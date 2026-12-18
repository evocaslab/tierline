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
        assert_eq!(
            lines(&done.stderr),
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
        assert!(String::from_utf8_lossy(&done.stderr).contains(taken));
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
}
