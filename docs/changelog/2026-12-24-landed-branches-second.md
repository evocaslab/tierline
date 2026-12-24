# claude/landed-branches-second

## What changed

- Fixed: with the network in use, an `origin` that names no default branch is exit 2; only `--no-fetch` uses the
  clone's `origin/HEAD`.
- Changed: `branches --delete` no longer runs `git worktree prune`, so a worktree on a disk that is not mounted keeps
  its `HEAD` and reflog. Worktree folders that are away are listed, and their branches are kept.
- Fixed: a rebase or bisect in a worktree whose folder is away still holds its branch, and a locked one no longer stops
  every run. A record that cannot be read is exit 2 and is named.
- Fixed: `landed` is exit 2 when `git` cannot say whether a branch is there, instead of judging the bare name.
- Fixed: the network calls also keep `GIT_SSH` and `GIT_SSH_VARIANT`. `GIT_CONFIG_*` stays stripped.

## Limits

- A branch with no commits of its own is kept only while it is at the default branch's tip. After any other landing it
  counts as merged and is deleted. No commit is lost; create it again.

## Tests

- `crates/tierline/tests/branches.rs`, committed first and run in CI before the fixes.

## Skipped

- No release and no tag.
