# claude/landed-branches-fixes

## What changed

- Fixed: `landed` judges a branch name as the local branch and as `origin`'s, never as a tag of the same name.
- Fixed: `landed` and `branches` read the default branch from `origin`, so a rename there is seen.
- Fixed: `branches` keeps a branch that a worktree is rebasing or bisecting, and deletes a local branch only while it
  is still at the commit judged.
- Changed: `branches` keeps a branch at the default branch's tip, which has no commits of its own, and says so.
- Fixed: a failed `git` call shows the last lines of its error output. The network calls keep `GIT_SSH_COMMAND` and
  `GIT_ASKPASS`, and `git` never prompts.

## Tests

- `crates/tierline/tests/branches.rs`: one test per fix, committed first and seen failing in CI.

## Skipped

- No release and no tag. `ssh` can still ask for a passphrase on the terminal; the tool's time limit ends it.
