# claude/landed-and-branches

## What changed

- New: `tierline landed <commit-or-branch>...` replaces `scripts/quality/landed-check.sh`: it fetches `origin`, then
  says per name whether it is in the default branch, and whether the primary checkout is level and clean.
- New: `tierline branches [DIR]` replaces `scripts/git/cleanup-branches.sh`. Unlike the script it is a dry run by
  default; `--delete` deletes. A branch of `origin` is deleted only while it is still at the commit judged, and a
  refused deletion does not stop the others (exit 1). A `git` or usage failure is exit 2.
- Breaking: `check`, rule `no-vendored`, also fails on `scripts/quality/landed-check.sh`,
  `scripts/git/cleanup-branches.sh` and `scripts/setup/setup-just.sh`. Remove them: use the two commands above and
  `uv tool install rust-just`.

## Tests

- `crates/tierline/tests/branches.rs` on real repositories with a bare `origin`: merged, squash-merged, unmerged,
  held by a worktree, default branch, refused by the remote, no remote.

## Skipped

- No release and no tag. This repository's own three scripts are removed here: its gate runs `check` from source.
  `just git-cleanup` and `just q-landed` run the commands from source, and `just setup-just` no longer sets up shell
  completion.
