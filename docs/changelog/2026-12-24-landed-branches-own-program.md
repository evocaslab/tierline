# claude/landed-branches-own-program

## What changed

- `tierline landed` and `tierline branches` were never released and are not part of `tierline`: they use the network and
  one deletes branches. They are now `gitlanded landed` and `gitlanded branches`, a program of this workspace that is
  not released (`crates/gitlanded`; a working name). Behaviour is unchanged, apart from the names in its messages and
  its time limit variable, `GITLANDED_TOOL_TIMEOUT`.
- Breaking: `check`, rule `no-vendored`, also fails on `scripts/setup/setup-just.sh`. Remove it and use
  `uv tool install rust-just`. It does not refuse copies of `landed-check.sh` or `cleanup-branches.sh`: no released
  program replaces them.
- Fixed: a file that cannot be reached (a permission error, say) is no longer read as absent where a rule must know.
- The four notes about the two commands are removed; git history keeps them
  ([D-261224](../decisions/D-261224-tierline-holds-offline-checks-only.md)).

## Tests

- `crates/gitlanded/tests/branches.rs`, the tests of the two commands, moved with them.

## Skipped

- No release and no tag. This repository's own copies of the three scripts stay removed: `just git-cleanup` and
  `just q-landed` run `gitlanded` from source, and `just setup-just` no longer sets up shell completion.
