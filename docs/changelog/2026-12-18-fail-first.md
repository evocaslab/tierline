# Fail-first order and parallel shards (feat/fail-first)

## Changed

- `tierline run` orders hooks fail-first from the tier records; `--order config` keeps the config order.
  `select --order fail-first` and `shard --order fail-first` do the same for their commands.
- `tierline run --shards N` or `--budget S` runs shards side by side: prefixed output, a log for each hook,
  the first red stops the others.
- `[run.locks]` in `dev-flow.toml` keeps hooks that must not run side by side in one shard. Older releases refuse
  the key.
- Breaking: new public fields and a new module in the library (`FlowFile.locks`, `shard::Request`, `order`).

## Measured

Three hooks of 3 s each with `prek` 0.6.1: 9.2 s in order, 3.1 to 3.3 s as three shards.

## Tests

Fixture repositories cover the order after a failure, shards within the predicted makespan plus 10 %, the stop of
the other shards, the logs, and lock groups in `run` and `shard`.

## Skipped

Lock groups across tiers or checkouts.
