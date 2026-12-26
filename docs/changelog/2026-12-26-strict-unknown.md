# claude/strict-unknown

## Added

- `check --strict` exits 2 when no rule fails but one that applies is unknown, for a caller that must not read "could
  not be judged" as a pass. A failing rule still exits 1. A rule skipped with a reason does not count.

Without the flag nothing changes: unknown rules are printed and the exit code stays 0. With it, a part the caller gave
no input for (`not run`, for example no `--base`) still does not count.

## Tests

One case in `crates/tierline/tests/check.rs` for each exit code, and the golden file of the command line.
