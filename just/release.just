# Releases: checks before tagging a version (scripts/release/).

# Check a release is ready: clean tree on main, tag (default v<version>) free and equal to the Cargo.toml version
[group('release')]
[positional-arguments]
release-check *args:
    scripts/release/check.sh "$@"
