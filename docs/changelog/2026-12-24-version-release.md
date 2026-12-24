# claude/version-release

## What changed

- `tierline version release [DIR] [--ref REF]` prints the version of the `release` part of `versions.yaml`
  (format `versions/0`), read from git at the ref (default `origin/main`), so a repository can read its released
  version with the pinned tool alone.
- Part of HQ item `B-261214-release-reader-in-tierline`.

## Tests

- `crates/tierline/tests/release.rs` runs the cases of `tests/fixtures/release-cases.json`; the glob reader has a
  unit test.

## Skipped

- The template's use of the command waits for a `tierline` release.
