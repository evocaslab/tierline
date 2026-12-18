# Per-hook results in records (feat/hook-results)

## Changed

- `record add --hooks FILE` keeps what each hook did as `hooks` on `tier-record/1`; lines without it stay valid.
- `shard --times-from-records N` takes each hook's median of the last N passes from the records, instead of `--times`.
- Breaking: `record::Record` has a new public field.

## Tests

A fixture records four runs and checks the median the plan uses, and a refused result word.
