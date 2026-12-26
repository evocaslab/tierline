# claude/small-wrong-results

## Fixed

- `tierline run --dir` runs the hooks in that checkout, not in the caller's folder.
- A tier given by its short name (`T0` to `T4`) gets the time limit of the tier.
- Two `[run.locks]` names that map to one lock file (`cargo/build` and `cargo_build`) no longer make `run` wait for
  itself for ever; they are one lock.

## Tests

One failing case per fix, in the crates.
