# `zone:<name>` references in `[select.zones]` (`B-261222-zone-refs-in-needs-and-safe`)

## Changed

- `[select.zones.<name>]` `needs` and `safe` accept `zone:<name>` references beside regexes, resolved from the
  repo-root zone file (`structure.yaml` by default; override with `[select] zone-file`).
- Zone file format: YAML with top-level `zones:` mapping each zone name to `{ paths: [regex, ...] }`; extra keys
  (`owner`, `test`, `generated`, `description`) are ignored. File order matters: the first matching zone wins.
- When no `zone:` reference is used anywhere, the zone file is not read.
- `tierline check` fails when a zone file is missing, unreadable or invalid, when a `zone:<name>` is unknown, or when
  a zoned entry using any `zone:` reference leaves a zone of the file out of both `needs` and `safe` (regex-only
  entries are unaffected).
- `tierline select` fails open (the hook runs) on a missing, unreadable or invalid zone file or an unknown
  `zone:<name>`.
- `map_id` covers the resolved zone definitions from the zone file when `zone:` references are used, so editing or
  reordering the zone file invalidates shadow evidence.
- Breaking: `flow::Zones` has a new public field `file`, and `select::Request` has a new public field
  `zone_file`.

## Tests

Unit tests for `zone-file` parsing, `ZoneFile::parse`, first-match-wins resolution, fail-open on missing/unknown
zones, and `map_id_with_zones`; CLI integration tests for `check` and `select`.
