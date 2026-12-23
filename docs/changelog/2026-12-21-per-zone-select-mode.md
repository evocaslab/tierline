# Per-zone select mode in output and records (`claude/fill-261220-per-zone-select-mode`)

Closes `B-261220-per-zone-select-mode`.

- `[select.zones.<name>] mode = "shadow" | "enforce"` already overrides `[select] mode` (landed with the gate parity
  work); this branch shows the effective mode of each zone.
- `tierline select` prints `zone_modes` (zone name to `enforce` or `shadow`), `tierline run --dry-run` prints it too,
  and the `shadow` part of a record carries it (`record add --selection` reads it from the saved answer).
- Tests: the end-to-end mixed `enforce` + `shadow` config asserts `zone_modes`.
