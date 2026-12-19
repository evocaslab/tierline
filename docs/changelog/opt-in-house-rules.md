### Added

- `tierline init --profile standard`: a setup without the house documents and the Atlas model. The default,
  `evocaslab`, writes what it wrote before.
- `dev-flow.toml` takes `[check] skip`, a list of rules to leave out; `--skip` adds to it. Older releases refuse a
  `dev-flow.toml` with this key.

Breaking: the Rust API of `evocaslab-tierline-core` has a new public field, `flow::FlowFile.check`.
