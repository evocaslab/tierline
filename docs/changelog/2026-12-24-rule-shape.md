- New: `tierline rules` and `tierline explain ID`: every rule of `check` has a catalogue entry (what, why, a bad and a
  good example that the tests run, fix, weight, basis, since, config keys).
- Breaking: a skip needs a reason (`--skip RULE=REASON`, `[check] skip = [{ rule = "...", reason = "..." }]`). A skip
  without one no longer applies and fails as `skip-no-reason`, so a `dev-flow.toml` written by
  `tierline init --profile standard` of 0.6.0 fails until its two skips get reasons. A skip of a rule that passes fails
  as `skip-unused`. Older releases refuse the table form: move the pin in the same commit.
- `check` prints the reason of each skip, each rule or part not run, and a count line on stderr; `--json` and
  `--format ommascore` carry the two new rules, and `suppression` has `why` and `added`.
