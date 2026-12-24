//! `landed` and `branches` on real repositories with a bare `origin`.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::os::unix::fs::PermissionsExt as _;

use common::{Fixture, lines};

const DATE: &str = "2030-01-01T00:00:00Z";

/// A repo whose `origin` is a bare clone inside its `.git`, so that it stays out of the work tree.
fn with_origin() -> Fixture {
    let repo = Fixture::empty();
    repo.commit("base", DATE);
    repo.git(&["init", "-q", "--bare", "-b", "main", ".git/origin.git"]);
    // Absolute: a relative one would be read from the worktree that fetches.
    let origin = repo.root().join(".git/origin.git");
    repo.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    repo.git(&["push", "-q", "origin", "main"]);
    repo
}

/// A pushed branch with one commit; `main` is checked out again after it.
fn branch(repo: &Fixture, name: &str) {
    repo.git(&["checkout", "-q", "-b", name, "main"]);
    repo.write(&format!("{}.txt", name.replace('/', "-")), name);
    repo.commit(name, DATE);
    repo.git(&["push", "-q", "origin", name]);
    repo.git(&["checkout", "-q", "main"]);
}

fn merge(repo: &Fixture, name: &str) {
    repo.git(&["merge", "-q", "--no-ff", "--no-edit", name]);
    repo.git(&["push", "-q", "origin", "main"]);
}

fn squash(repo: &Fixture, name: &str) {
    repo.git(&["merge", "-q", "--squash", name]);
    repo.commit("squashed", DATE);
    repo.git(&["push", "-q", "origin", "main"]);
}

fn run(repo: &Fixture, args: &[&str]) -> (String, i32) {
    let done = repo.run(args);
    let mut all = lines(&done.stdout);
    all.extend(lines(&done.stderr));
    (all.join("\n"), done.status.code().unwrap())
}

fn local(repo: &Fixture) -> String {
    repo.git_out(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])
}

fn remote(repo: &Fixture) -> String {
    repo.git_out(&["ls-remote", "--heads", "origin"])
}

/// One branch of each kind: merged, squash-merged, unmerged, and merged but held by a worktree.
fn all_kinds() -> Fixture {
    let repo = with_origin();
    for name in ["feat/merged", "fix/squashed", "chore/open", "docs/held"] {
        branch(&repo, name);
    }
    merge(&repo, "feat/merged");
    merge(&repo, "docs/held");
    squash(&repo, "fix/squashed");
    repo.git(&["branch", "other/merged", "main"]);
    repo.git(&["worktree", "add", "-q", ".git/held", "docs/held"]);
    repo
}

#[test]
fn landed_passes_a_merged_branch_and_notes_what_is_left() {
    let repo = all_kinds();
    let (out, code) = run(&repo, &["landed", "feat/merged", "docs/held"]);
    assert_eq!(code, 0, "{out}");
    for line in [
        "ok    feat/merged: ancestor of origin/main",
        "note  feat/merged: local branch still exists",
        "note  feat/merged: remote branch still exists",
        "note  docs/held: a worktree is still on this branch",
        "ok    primary checkout is on main",
        "ok    primary checkout has no tracked changes",
        "ok    main is level with origin/main",
    ] {
        assert!(out.contains(line), "no {line:?} in {out}");
    }
}

#[test]
fn landed_fails_unmerged_squash_merged_and_unknown_names() {
    let repo = all_kinds();
    for (name, line) in [
        ("chore/open", "chore/open: NOT an ancestor of origin/main"),
        (
            "fix/squashed",
            "fix/squashed: NOT an ancestor of origin/main",
        ),
        ("nothing", "nothing: not a commit or branch known here"),
    ] {
        let (out, code) = run(&repo, &["landed", name]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(&format!("FAIL  {line}")), "{out}");
    }
}

#[test]
fn landed_fails_a_primary_checkout_that_is_not_level_and_clean() {
    let repo = all_kinds();
    repo.git(&["checkout", "-q", "chore/open"]);
    repo.write("chore-open.txt", "changed");
    let (out, code) = run(&repo, &["landed", "feat/merged", "--dir", ".git/held"]);
    assert_eq!(code, 1, "{out}");
    for line in [
        "FAIL  primary checkout is on chore/open, not main",
        "FAIL  primary checkout has uncommitted tracked changes",
        "FAIL  main differs from origin/main (ahead or behind)",
    ] {
        assert!(out.contains(line), "no {line:?} in {out}");
    }
}

#[test]
fn landed_fetches_unless_told_not_to() {
    let repo = with_origin();
    repo.git(&["clone", "-q", ".git/origin.git", ".git/other"]);
    repo.git(&[
        "-C",
        ".git/other",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "x",
    ]);
    repo.git(&["-C", ".git/other", "push", "-q", "origin", "main"]);
    let (out, code) = run(&repo, &["landed", "--no-fetch", "main"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("note  origin not fetched"), "{out}");
    let (out, code) = run(&repo, &["landed", "main"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAIL  main differs from origin/main"), "{out}");
}

#[test]
fn without_a_remote_both_stop_with_exit_2_and_delete_nothing() {
    let repo = Fixture::empty();
    repo.commit("base", DATE);
    repo.git(&["branch", "feat/merged", "main"]);
    for args in [
        &["landed", "feat/merged"][..],
        &["branches"],
        &["branches", "--delete"],
        &["branches", "--no-fetch"],
    ] {
        let (out, code) = run(&repo, args);
        assert_eq!(code, 2, "{args:?}: {out}");
    }
    assert!(local(&repo).contains("feat/merged"));
}

#[test]
fn branches_is_a_dry_run_by_default() {
    let repo = all_kinds();
    let before = (local(&repo), remote(&repo));
    for args in [&["branches"][..], &["branches", "--dry-run"]] {
        let (out, code) = run(&repo, args);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("would run: git branch --delete --force feat/merged"));
        assert!(out.contains("would run: git push --quiet origin --delete feat/merged"));
        assert!(!out.contains("Deleted origin/"), "{out}");
        assert_eq!((local(&repo), remote(&repo)), before);
    }
}

#[test]
fn branches_delete_takes_only_merged_agent_branches_no_worktree_holds() {
    let repo = all_kinds();
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Deleted origin/feat/merged"), "{out}");
    let (local, remote) = (local(&repo), remote(&repo));
    assert!(!local.contains("feat/merged") && !remote.contains("feat/merged"));
    for kept in ["main", "fix/squashed", "chore/open", "docs/held"] {
        assert!(local.contains(kept), "{kept}: {local}");
        assert!(remote.contains(kept), "{kept}: {remote}");
    }
    assert!(local.contains("other/merged"), "{local}");
    let listed = out.split("Not merged").nth(1).unwrap();
    assert!(listed.contains("chore/open") && listed.contains("fix/squashed"));
}

#[test]
fn branches_never_delete_the_default_branch_whatever_its_name() {
    let repo = with_origin();
    repo.git(&["checkout", "-q", "-b", "docs/trunk"]);
    repo.git(&["push", "-q", "origin", "docs/trunk"]);
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/docs/trunk",
    ]);
    repo.git(&["checkout", "-q", "main"]);
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 0, "{out}");
    assert!(local(&repo).contains("docs/trunk"));
    assert!(remote(&repo).contains("docs/trunk"));
}

#[test]
fn a_branch_origin_protects_is_reported_and_kept_there() {
    let repo = with_origin();
    branch(&repo, "feat/merged");
    merge(&repo, "feat/merged");
    let hook = ".git/origin.git/hooks/pre-receive";
    repo.write(hook, "#!/bin/sh\nexit 1\n");
    let path = repo.root().join(hook);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAILED"), "{out}");
    assert!(remote(&repo).contains("feat/merged"));
}
