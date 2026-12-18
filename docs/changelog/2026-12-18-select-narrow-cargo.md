# Narrow cargo hooks to packages (claude/fill-261218-select-cargo-affected-packages)

## Changed

- `[select.narrow] cargo = [...]` in `dev-flow.toml`; for a listed hook `select` adds `narrowed`, the `--package`
  arguments of the changed workspace members and their dependents. `command` and `run` still run the whole hook.
- Breaking: `flow::FlowFile`, `select::Request` and `select::Selection` have new public fields.

## Tests

A fixture workspace in core (dependents, inherited and target-table path dependencies, each fallback) and one CLI test.

## Not done

`tierline run` does not pass the arguments to the hook: its record would call a narrowed pass a whole one.
