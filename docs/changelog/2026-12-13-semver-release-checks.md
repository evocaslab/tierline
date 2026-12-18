# semver-release-checks

## Changed

- Releases follow SemVer, and the checks refuse a wrong number: `scripts/release/bump.sh` (tag greater than the last
  tag, a changelog section for a bump, `Breaking:` line matches the bump, no golden CLI line removed under a
  non-breaking bump; also the `release-bump` gate stage), a golden test of the CLI surface, and `cargo semver-checks`
  in the release workflow. Backlog: `B-261213-tierline-semver-release-checks` (HQ).

## For the next release

- Breaking: the Rust API of `evocaslab-tierline-core` has new public fields since 0.3.3 (`Evidence.records`,
  `FlowFile.full_on`), so code that builds these structs literally stops compiling. The next release is 0.4.0.

## Tests

- `tests/test_release_bump.py` (nine cases) and `crates/tierline/tests/golden.rs`.
