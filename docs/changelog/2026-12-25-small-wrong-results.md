# claude/small-wrong-results

## Fixed

- Two `[run.locks]` names that map to one lock file (`cargo/build` and `cargo_build`) no longer make `run` wait for
  itself for ever; they are one lock.

## Tests

One failing case per fix, in the crates.
