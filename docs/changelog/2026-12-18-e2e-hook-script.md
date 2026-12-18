# fix/e2e-hook-script

## What changed

- `tierline check` now counts a hook or recipe line that runs a Playwright script (such as `playwright-hook.sh`) as an
  e2e run, so it fails the `tiers` rule in the landing tier unless the hook selects its files.

## Tests

- `crates/tierline/tests/check.rs`: a script hook with and without a `files` selection, and commands that run no test.
