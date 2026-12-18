# fix/tier-line-code-span

## What changed

- `tierline check` now says that a tier line names nothing in backticks, instead of only saying that the tier maps to
  nothing that exists.

## Tests

- `crates/tierline/tests/check.rs`: a tier line without a code span gets the new message.
