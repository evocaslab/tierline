# claude/no-false-pass

## What changed

`run`, `check` and `record check` no longer answer "pass" for what they did not check. Stricter; what to do when
something turns red:

- `run` where no hook ran (every hook `manual`, deferred by the selection, or matching no file) says `nothing ran,
  not a pass`, exits 1 and records nothing. Give the gate at least one hook that runs: `always_run: true`. A hook the
  runner skips for lack of files is recorded as `skipped`, not `pass`.
- `run --base` whose changes need no hook exits 0, says `nothing selected, N hooks deferred, not recorded` (result
  `nothing` in `--result`) and writes no record. A repository that lands docs-only changes on
  `record check --allow-deferred` needs one `always_run` hook, so that such a change still gets a record.
- `record check` does not accept a recorded pass with `ran: 0`, also with `--allow-deferred`. Run the tier again with
  a hook that runs.
- `check`, rule `tiers`: a gate recipe (`q-check` and what the T2 line names) that only runs `true`, `:`, `exit 0`,
  `echo` or `printf` fails. Make it run the gate, or delete it when the repo has no such gate.
- `check`, rule `release`: a release recipe that tags with no check before the tag fails. Put the gate first
  (`release version: q-check`, or call it in the script before `git tag`).
- A skipped rule (`--skip`, `[check] skip`) is shown in every output with its state: a `skipped (...)` line on stderr,
  a `suppression` object in `--json` and in `--format ommascore`. A reader of the JSON must not count a finding that
  has `suppression`. A skip carries no reason, so a skipped failing rule rejects under the `strict@1` policy of
  OmmaScore. When every rule that applies is skipped, `check` exits 1 (`--warn` still exits 0).
- Rust API of `evocaslab-tierline-core`: `check::Finding` has a new field `suppression`, and `check::check` returns
  the findings of skipped rules; use `Finding::fails`.

## Tests

- New cases in `crates/tierline/tests/run.rs`, `check.rs` and `record.rs`.

## Skipped

- A reason for a skip and documentation per rule wait for the shared rule shape.
