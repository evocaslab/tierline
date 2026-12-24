# claude/landed-branches-strict-records

## What changed

- Fixed: `branches` reads the `HEAD` of every worktree record, so a record that `git worktree list` leaves out still
  holds its branch. A `HEAD` that is missing, empty or unreadable is exit 2 and is named.
- Fixed: the fetch of `landed` and `branches` no longer starts `git`'s maintenance, which prunes worktree records
  (by default in newer `git`: at once for a damaged one, after three months for a folder that is away).
- Fixed: a bare repository's `HEAD` branch is held.
- Fixed: a git folder whose path cannot be read back (not UTF-8) is exit 2, instead of hiding every hold.
- Fixed: only "not found" counts as an absent file; a permission error is reported.

## Tests

- `crates/tierline/tests/branches.rs`, committed first and run in CI before the fixes.

## Skipped

- No release and no tag.
