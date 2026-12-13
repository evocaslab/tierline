# feat/strict-verdict-docs

## What changed

- New: `tierline check --format ommascore [--subject NAME]` prints one `check-result/1` record per rule, for
  `ommascore verdict`. The exit code is that of a plain `check`.
- CI judges this repo's flow and documents together under OmmaScore's `strict@1` policy (it was `standard@1` on the
  documents only), with the required checks of `main` read from GitHub.
- The docs page is interactive: pick a repo kind, break one thing, read what `check` says; tiers and budgets beside
  it. The README's top block links to it.

## Tests

- `crates/tierline/tests/records.rs`: the records of the fixture repository, a broken rule, an unknown, the subject
  and the arguments.

## Skipped

- CI has no atlas binary, so `diagram` is `unknown` in that verdict.
