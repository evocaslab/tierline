# feat/tierline-subcommands

## What changed

- New: `tierline placement`, `tierline offline` and `tierline prepare` print the `[placement."<action>"]` rows, `offline`
  and `prepare` of `dev-flow.toml` (`--dir`, `--json`). A refused file is one `dev-flow.toml: ...` line, exit 1.
- The release limit stays `tierline budget release`.

## Skipped

- The PyPI release and HQ's `tool` pin bump are separate steps.
