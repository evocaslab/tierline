# feat/check-skip

## What changed

- New: `tierline check --skip RULE` (repeatable) leaves a rule out of the run and of every output format, so a repo
  that does not follow a house rule (for example `agents`) can still use the other rules. An unknown name is refused
  with exit 2.

## Tests

- `crates/tierline/tests/check.rs`: a skipped rule is not printed; a wrong name exits 2.
