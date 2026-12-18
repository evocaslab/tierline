# Zones and periodic tiers (feat/select-zones)

## Changed

- `[select]` takes `unmapped`, `mode` and `[select.zones.<name>]`; `select` reports `would_skip` and skips a zoned hook
  only under `mode = "enforce"`. New flag `select --shadow`.
- `[periodic.<name>]`; `record add` and `record check` take a declared name as `--tier`; `proof` adds `periodic`.
- Breaking: a `full-on` pattern that cannot be read is refused (it made a full run before); `flow::FlowFile` and
  `select::Request` have new public fields.

## Tests

Refusals of each new key; CLI fixtures for shadow, enforce, unmapped and needed paths, a declared tier name, and a
recent, stale and red periodic tier.

## Not done

No repo gate is changed by this: zones are opt-in per repo. `covers` is read and not yet used.
