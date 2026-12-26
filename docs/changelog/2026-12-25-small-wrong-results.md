# claude/small-wrong-results

## Fixed

- `stats` gives the nearest-rank p90: of ten times the ninth, not the largest.
- Each zone with `requires-periodic` judges the periodic pass by its own `max-age`; a stricter zone no longer
  makes another zone of the same tier run. In the Rust API `Request.periodic` is now keyed by zone name.
- `run --ref` reads periodic passes from that notes ref too.
- `tierline run --dir` runs the hooks in that checkout, not in the caller's folder.
- A tier given by its short name (`T0` to `T4`) gets the time limit of the tier.
- Two `[run.locks]` names that map to one lock file (`cargo/build` and `cargo_build`) no longer make `run` wait for
  itself for ever; they are one lock.

## Tests

One failing case per fix, in the crates.
