### Added

- `tierline crates [DIR]`: per cargo package the lines in `src`, the integration-test binaries and the cycles between
  top-level modules; exits 1 over a limit. `[crates]` in `dev-flow.toml` sets the limits, and older releases refuse a
  file with that table. `flow::FlowFile` of the core crate has new public fields `crate_limits` and `crate_overrides`.
