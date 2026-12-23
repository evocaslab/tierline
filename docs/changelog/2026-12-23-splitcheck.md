### Added

- `splitcheck`, a new crate of the workspace (not released yet): names source files over 1500 lines, Cargo packages over
  30000 lines, extra integration-test binaries and module cycles, and fails only on a new or grown one against the
  baseline in `splitcheck.toml`. It takes the place of the unreleased `tierline crates` command.
