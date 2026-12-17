# claude/time-carried-budget

## What changed

- New options of `tierline time`, for a script that has its own limits or times one run in several steps: `--limit S`,
  `--spent S`, `--warn-only`, `--keep-if-exists FILE` and `--long TEXT=S`. With `--long`, `--result` adds `long_seen`.
  Without these options nothing changes.
- Gate-change: `--limit`, `--long`, `--warn-only` and `--keep-if-exists` let a run live past the limit of
  `dev-flow.toml`; a caller asks for it on its command line.

## Tests

- `tests/carried.rs`: each option, the unchanged result without them and refused values.

## Skipped

- No test drives the race that pausing the run before a stop closes.
