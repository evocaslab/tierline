# semver-release-checks

## Changed

- Releases follow SemVer, and the checks refuse a wrong number: `scripts/release/bump.sh` (tag greater than the last
  tag, a changelog section for a bump, `Breaking:` line matches the bump, no golden CLI line removed under a
  non-breaking bump; also the `release-bump` gate stage), a golden test of the CLI surface, and `cargo semver-checks`
  in the release workflow. Backlog: `B-261213-tierline-semver-release-checks` (HQ).

## Tests

- `tests/test_release_bump.py` (nine cases) and `crates/tierline/tests/golden.rs`.
