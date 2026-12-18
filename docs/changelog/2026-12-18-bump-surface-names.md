# bump-surface-names

## Fixed

- `scripts/release/bump.sh` no longer refuses a patch release because help text was reworded: it compares the names in
  the golden CLI surface (commands, arguments, options, defaults, exit codes, variables, JSON keys), not its lines.
