# `run` hands narrowed packages to a cargo hook (feat/run-narrowed)

## Changed

- `tierline run --base` gives a hook of `[select.narrow]` its `--package` arguments in `TIERLINE_PACKAGES`, and lists
  it in `deferred`: such a pass is never carried and `record check` needs `--allow-deferred`.
- `shard --times-from-records` ignores the seconds of a hook its record lists as deferred.
- Breaking: `tierline_core::run::Step` has a new public field `packages`.

## Tests

Core case for the plan.
