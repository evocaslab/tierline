### Added

- `tierline plan --base REF [--json]` picks the narrowest safe gate for the diff since a base from the new
  `[[gate.scopes]]` of `dev-flow.toml`, and says why for each path. It takes the full gate (`[tiers] T2`) when no
  scope is declared, a path matches none, or a lockfile, workflow or gate configuration changed. It only reports:
  nothing runs. Older releases refuse a `dev-flow.toml` with `[gate]`, and code that builds `flow::FlowFile` literally
  must add the new `tiers` and `gate` fields.
