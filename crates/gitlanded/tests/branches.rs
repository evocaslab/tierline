//! `gitlanded landed` and `gitlanded branches` on real repositories with a bare `origin`.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;
use std::time::{Duration, Instant};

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
        assert!(out.contains("would run: git update-ref --no-deref -d refs/heads/feat/merged "));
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
        "-C",
        ".git/origin.git",
        "symbolic-ref",
        "HEAD",
        "refs/heads/docs/trunk",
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
    assert!(out.contains("pre-receive hook declined"), "{out}");
    assert!(remote(&repo).contains("feat/merged"));
}

/// Add `content` as one more commit of `name`, push it, and go back to `main`.
fn grow(repo: &Fixture, name: &str, content: &str) {
    repo.git(&["checkout", "-q", name]);
    repo.write(&format!("{content}.txt"), content);
    repo.commit(content, DATE);
    repo.git(&["push", "-q", "origin", name]);
    repo.git(&["checkout", "-q", "main"]);
}

fn hook(repo: &Fixture, path: &str, script: &str) {
    repo.write(path, script);
    let path = repo.root().join(path);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn landed_judges_the_local_and_the_origin_branch_of_a_name_and_never_a_tag() {
    let repo = with_origin();
    branch(&repo, "feat/behind");
    branch(&repo, "feat/tagged");
    merge(&repo, "feat/behind");
    merge(&repo, "feat/tagged");
    // The local branch stays at a landed commit, origin's has one more.
    grow(&repo, "feat/behind", "late");
    repo.git(&["branch", "-f", "feat/behind", "main"]);
    // Only origin has the branch, and a tag of the same name points at a landed commit.
    grow(&repo, "feat/tagged", "later");
    repo.git(&["branch", "-D", "feat/tagged"]);
    repo.git(&["tag", "feat/tagged", "main"]);
    for name in ["feat/behind", "feat/tagged"] {
        let (out, code) = run(&repo, &["landed", name]);
        assert_eq!(code, 1, "{out}");
        let line =
            format!("FAIL  {name}: NOT an ancestor of origin/main (refs/remotes/origin/{name})");
        assert!(out.contains(&line), "no {line:?} in {out}");
    }
}

#[test]
fn landed_reads_head_as_the_checkout_not_as_origins_default() {
    let repo = with_origin();
    repo.git(&["remote", "set-head", "origin", "main"]);
    repo.git(&["worktree", "add", "-q", "-b", "feat/open", ".git/open"]);
    repo.git(&[
        "-C",
        ".git/open",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "x",
    ]);
    let (out, code) = run(&repo, &["landed", "HEAD", "--dir", ".git/open"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("FAIL  HEAD: NOT an ancestor of origin/main"),
        "{out}"
    );
}

#[test]
fn a_failed_git_call_says_why() {
    let repo = with_origin();
    repo.git(&["remote", "set-url", "origin", "/nonexistent/origin.git"]);
    for args in [&["landed", "main"][..], &["branches"]] {
        let (out, code) = run(&repo, args);
        assert_eq!(code, 2, "{out}");
        assert!(
            out.contains("does not appear to be a git repository"),
            "{out}"
        );
    }
}

#[test]
fn network_calls_keep_the_callers_ssh_command_and_never_prompt() {
    let repo = with_origin();
    repo.git(&["remote", "set-url", "origin", "ssh://git@example.invalid/x"]);
    let ssh = "echo own-ssh prompt=$GIT_TERMINAL_PROMPT >&2; false";
    let done = repo.run_with(&["landed", "main"], &[("GIT_SSH_COMMAND", ssh)]);
    let out = lines(&done.stderr).join("\n");
    assert_eq!(done.status.code(), Some(2), "{out}");
    assert!(out.contains("own-ssh prompt=0"), "{out}");
}

#[test]
fn branches_keep_a_branch_a_worktree_is_rebasing_or_bisecting() {
    let repo = with_origin();
    branch(&repo, "feat/rebased");
    branch(&repo, "fix/bisected");
    grow(&repo, "fix/bisected", "second");
    merge(&repo, "feat/rebased");
    merge(&repo, "fix/bisected");
    repo.git(&["worktree", "add", "-q", ".git/rebasing", "feat/rebased"]);
    repo.git(&[
        "-C",
        ".git/rebasing",
        "-c",
        "sequence.editor=sed -i.bak s/^pick/edit/",
        "rebase",
        "-q",
        "-i",
        "HEAD~1",
    ]);
    repo.git(&["worktree", "add", "-q", ".git/bisecting", "fix/bisected"]);
    repo.git(&["-C", ".git/bisecting", "bisect", "start", "HEAD", "HEAD~2"]);
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 0, "{out}");
    let (local, remote) = (local(&repo), remote(&repo));
    for kept in ["feat/rebased", "fix/bisected"] {
        assert!(local.contains(kept), "{kept}: {local}");
        assert!(remote.contains(kept), "{kept}: {remote}");
    }
}

#[test]
fn a_local_branch_that_moved_after_it_was_judged_is_kept() {
    let repo = with_origin();
    for name in ["feat/a", "feat/b", "chore/open"] {
        branch(&repo, name);
    }
    merge(&repo, "feat/a");
    merge(&repo, "feat/b");
    // While feat/a is deleted, feat/b moves to an unmerged commit.
    hook(
        &repo,
        ".git/hooks/reference-transaction",
        "#!/bin/sh\n\
         [ \"$1\" = committed ] && grep -q ' 0\\{40\\} refs/heads/feat/a$' &&\n\
         git update-ref refs/heads/feat/b refs/heads/chore/open\n\
         exit 0\n",
    );
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 1, "{out}");
    let local = local(&repo);
    assert!(!local.contains("feat/a"), "{local}");
    assert!(local.contains("feat/b"), "{out}");
}

#[test]
fn the_default_branch_is_the_one_origin_has_now() {
    let repo = with_origin();
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);
    repo.git(&["checkout", "-q", "-b", "docs/trunk"]);
    repo.git(&["push", "-q", "origin", "docs/trunk"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&[
        "-C",
        ".git/origin.git",
        "symbolic-ref",
        "HEAD",
        "refs/heads/docs/trunk",
    ]);
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Merged into origin/docs/trunk:"), "{out}");
    assert!(remote(&repo).contains("docs/trunk"), "{out}");
    let (out, _) = run(&repo, &["landed", "main"]);
    assert!(out.contains("ancestor of origin/docs/trunk"), "{out}");
}

#[test]
fn branches_keep_a_branch_with_no_commits_of_its_own_and_say_why() {
    let repo = with_origin();
    repo.git(&["branch", "feat/new", "main"]);
    repo.git(&["push", "-q", "origin", "feat/new"]);
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 0, "{out}");
    assert!(local(&repo).contains("feat/new"), "{out}");
    assert!(remote(&repo).contains("feat/new"), "{out}");
    let why = "At the tip of origin/main, no commits of their own (kept):";
    let listed = out.split(why).nth(1).unwrap_or_default();
    assert!(
        listed.contains("  feat/new") && listed.contains("  origin/feat/new"),
        "{out}"
    );
}

#[test]
fn an_origin_that_names_no_default_branch_stops_both_unless_not_fetching() {
    let repo = with_origin();
    repo.git(&[
        "-C",
        ".git/origin.git",
        "update-ref",
        "--no-deref",
        "HEAD",
        "main",
    ]);
    for args in [
        &["landed", "main"][..],
        &["branches"],
        &["branches", "--delete"],
    ] {
        let (out, code) = run(&repo, args);
        assert_eq!(code, 2, "{args:?}: {out}");
        assert!(out.contains("origin names no default branch"), "{out}");
    }
    for args in [
        &["landed", "--no-fetch", "main"][..],
        &["branches", "--no-fetch"],
    ] {
        let (out, code) = run(&repo, args);
        assert_eq!(code, 0, "{args:?}: {out}");
    }
}

/// A merged branch that a worktree `.git/away` is rebasing, and then the folder is moved away, as when its disk is not
/// mounted. With `lock`, the worktree is locked first.
fn rebasing_in_a_folder_that_is_away(lock: bool) -> Fixture {
    let repo = with_origin();
    branch(&repo, "feat/rebased");
    merge(&repo, "feat/rebased");
    repo.git(&["worktree", "add", "-q", ".git/away", "feat/rebased"]);
    repo.git(&[
        "-C",
        ".git/away",
        "-c",
        "sequence.editor=sed -i.bak s/^pick/edit/",
        "rebase",
        "-q",
        "-i",
        "HEAD~1",
    ]);
    if lock {
        repo.git(&["worktree", "lock", ".git/away"]);
    }
    std::fs::rename(
        repo.root().join(".git/away"),
        repo.root().join(".git/elsewhere"),
    )
    .unwrap();
    repo
}

#[test]
fn a_worktree_whose_folder_is_away_keeps_its_record_and_its_branch() {
    for lock in [false, true] {
        let repo = rebasing_in_a_folder_that_is_away(lock);
        let (out, code) = run(&repo, &["branches", "--delete"]);
        assert_eq!(code, 0, "locked {lock}: {out}");
        assert!(
            local(&repo).contains("feat/rebased"),
            "locked {lock}: {out}"
        );
        assert!(
            remote(&repo).contains("feat/rebased"),
            "locked {lock}: {out}"
        );
        assert!(repo.root().join(".git/worktrees/away/HEAD").is_file());
        let listed = out.split("Worktree folders that are away").nth(1);
        assert!(listed.is_some_and(|l| l.contains("/.git/away")), "{out}");
    }
}

#[test]
fn a_hold_record_that_cannot_be_read_stops_with_its_name() {
    let repo = with_origin();
    repo.write(".git/BISECT_START/x", "");
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("BISECT_START"), "{out}");
    // The main checkout is no worktree to remove.
    assert!(!out.contains("git worktree remove"), "{out}");
}

/// A pushed and merged `feat/held`, checked out in the worktree `.git/held`.
fn merged_in_a_worktree() -> Fixture {
    let repo = with_origin();
    branch(&repo, "feat/held");
    merge(&repo, "feat/held");
    repo.git(&["worktree", "add", "-q", ".git/held", "feat/held"]);
    repo
}

#[test]
fn a_worktree_git_no_longer_lists_still_holds_its_branch() {
    let repo = merged_in_a_worktree();
    // `git worktree list` leaves out a record with an empty `gitdir`, and exits 0.
    repo.write(".git/worktrees/held/gitdir", "");
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 0, "{out}");
    assert!(local(&repo).contains("feat/held"), "{out}");
    assert!(remote(&repo).contains("feat/held"), "{out}");
}

#[test]
fn the_fetch_never_lets_git_prune_a_worktree_record() {
    let repo = merged_in_a_worktree();
    repo.write(".git/worktrees/held/gitdir", "");
    // Newer `git` does this by default: the maintenance after a fetch prunes worktree records.
    repo.git(&["config", "maintenance.strategy", "geometric"]);
    repo.git(&["config", "maintenance.autoDetach", "false"]);
    let (out, code) = run(&repo, &["branches"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        repo.root().join(".git/worktrees/held/HEAD").is_file(),
        "{out}"
    );
}

#[test]
fn a_worktree_record_without_a_readable_head_stops_with_its_name() {
    for damage in ["empty", "missing", "a folder"] {
        let repo = merged_in_a_worktree();
        repo.write(".git/worktrees/held/gitdir", "");
        let head = repo.root().join(".git/worktrees/held/HEAD");
        match damage {
            "empty" => std::fs::write(&head, "").unwrap(),
            "missing" => std::fs::remove_file(&head).unwrap(),
            _ => {
                std::fs::remove_file(&head).unwrap();
                std::fs::create_dir_all(&head).unwrap();
            }
        }
        let (out, code) = run(&repo, &["branches", "--delete"]);
        assert_eq!(code, 2, "{damage}: {out}");
        assert!(out.contains("worktrees/held/HEAD"), "{damage}: {out}");
        assert!(local(&repo).contains("feat/held"), "{damage}: {out}");
        assert!(remote(&repo).contains("feat/held"), "{damage}: {out}");
    }
}

#[test]
fn a_record_that_cannot_be_reached_is_not_an_absent_one() {
    let repo = with_origin();
    // A file where the folder of the record belongs: asking for the record fails, and not with "not found".
    repo.write(".git/rebase-merge", "");
    let (out, code) = run(&repo, &["branches", "--delete"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("rebase-merge/head-name"), "{out}");
}

#[test]
fn a_bare_repository_holds_the_branch_its_head_names() {
    let repo = with_origin();
    branch(&repo, "feat/served");
    merge(&repo, "feat/served");
    repo.git(&["clone", "-q", "--bare", ".git/origin.git", ".git/bare.git"]);
    let fetch = "+refs/heads/*:refs/remotes/origin/*";
    repo.git(&[
        "-C",
        ".git/bare.git",
        "config",
        "remote.origin.fetch",
        fetch,
    ]);
    repo.git(&[
        "-C",
        ".git/bare.git",
        "symbolic-ref",
        "HEAD",
        "refs/heads/feat/served",
    ]);
    let (out, code) = run(&repo, &["branches", ".git/bare.git", "--delete"]);
    assert_eq!(code, 0, "{out}");
    let heads = repo.git_out(&["-C", ".git/bare.git", "for-each-ref", "refs/heads"]);
    assert!(heads.contains("refs/heads/feat/served"), "{out}");
    assert!(remote(&repo).contains("feat/served"), "{out}");
}

// Linux only: other file systems refuse a name that is not UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn a_git_folder_whose_path_cannot_be_read_back_stops() {
    use std::os::unix::ffi::OsStrExt as _;

    let repo = with_origin();
    repo.git(&["clone", "-q", ".git/origin.git", ".git/plain"]);
    let odd = repo
        .root()
        .join(".git")
        .join(std::ffi::OsStr::from_bytes(b"odd-\xff"));
    std::fs::rename(repo.root().join(".git/plain"), &odd).unwrap();
    let done = repo.command(&["branches"]).arg(&odd).output().unwrap();
    let out = lines(&done.stderr).join("\n");
    assert_eq!(done.status.code(), Some(2), "{out}");
    assert!(out.contains("is not a folder"), "{out}");
}

#[test]
fn a_show_ref_that_fails_is_unknown_not_an_absent_branch() {
    let repo = with_origin();
    branch(&repo, "feat/merged");
    merge(&repo, "feat/merged");
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
        .unwrap();
    hook(
        &repo,
        ".git/fake/git",
        &format!(
            "#!/bin/sh\ncase \" $* \" in *' show-ref '*) exit 128 ;; esac\nexec '{}' \"$@\"\n",
            real.display()
        ),
    );
    let fake = repo.root().join(".git/fake");
    let path = format!("{}:{}", fake.display(), std::env::var("PATH").unwrap());
    let done = repo.run_with(&["landed", "feat/merged"], &[("PATH", &path)]);
    let out = lines(&done.stderr).join("\n");
    assert_eq!(done.status.code(), Some(2), "{out}");
    assert!(out.contains("show-ref"), "{out}");
}

#[test]
fn network_calls_keep_git_ssh_and_its_variant() {
    let repo = with_origin();
    repo.git(&["remote", "set-url", "origin", "ssh://git@example.invalid/x"]);
    hook(
        &repo,
        ".git/own-ssh",
        "#!/bin/sh\n[ \"$1\" = -G ] && exit 0\necho own-git-ssh \"$@\" >&2\nexit 1\n",
    );
    let ssh = repo.root().join(".git/own-ssh");
    let envs = [
        ("GIT_SSH", ssh.to_str().unwrap()),
        ("GIT_SSH_VARIANT", "simple"),
    ];
    let done = repo.run_with(&["landed", "main"], &envs);
    let out = lines(&done.stderr).join("\n");
    assert_eq!(done.status.code(), Some(2), "{out}");
    // The `simple` variant takes no options, so the host comes first.
    assert!(out.contains("own-git-ssh git@example.invalid"), "{out}");
}

/// Whether the process still runs; a zombie, which only waits to be reaped, does not.
fn runs(pid: &str) -> bool {
    let done = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let state = String::from_utf8_lossy(&done.stdout);
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

#[test]
fn a_call_over_the_time_limit_is_stopped_with_what_it_started() {
    let repo = with_origin();
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
        .unwrap();
    let pid_file = repo.root().join(".git/child.pid");
    // Only the fetch hangs, in a child of its own.
    hook(
        &repo,
        ".git/fake/git",
        &format!(
            "#!/bin/sh\ncase \" $* \" in *' fetch '*) sleep 60 & echo $! >'{}'; wait ;; esac\nexec '{}' \"$@\"\n",
            pid_file.display(),
            real.display()
        ),
    );
    let fake = repo.root().join(".git/fake");
    let path = format!("{}:{}", fake.display(), std::env::var("PATH").unwrap());
    let started = Instant::now();
    let envs = [("PATH", path.as_str()), ("GITLANDED_TOOL_TIMEOUT", "3")];
    let done = repo.run_with(&["landed", "main"], &envs);
    assert!(started.elapsed() < Duration::from_secs(30));
    let out = lines(&done.stderr).join("\n");
    assert_eq!(done.status.code(), Some(2), "{out}");
    assert!(
        out.contains("`git fetch -q origin` failed (exit 124)"),
        "{out}"
    );
    let pid = std::fs::read_to_string(pid_file).unwrap();
    let pid = pid.trim();
    // The kill is asynchronous.
    let end = Instant::now() + Duration::from_secs(10);
    while runs(pid) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!runs(pid), "the child of git still runs");
}
