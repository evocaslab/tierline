# Evidence for enforcing zones (claude/shadow-evidence)

## Changed

- New command `tierline shadow`: says per zoned hook whether the records of shadow mode allow `mode = "enforce"`.
- While zones only report, `run --base` keeps the zone map's name and `would_skip` in its record;
  `record add --selection FILE` keeps them from a saved answer of `select`, which now has `zones_map`.
- `check` refuses `mode = "enforce"` for a zoned hook that no `[periodic.<name>]` blocking a release or a deploy
  covers.
- Breaking: `record::Record` of the Rust library has a new public field `shadow`.

## Tests

Unit tests of the verdict (ready, a failed skip, unproven runs, the map name); CLI fixtures for a shadow run, a full
run, a saved selection, a selection of another commit and the enforce refusal.
