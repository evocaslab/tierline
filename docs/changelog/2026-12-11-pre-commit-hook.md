# feat/pre-commit-hook

## What changed

- `.pre-commit-hooks.yaml` ships a `tierline` hook (`tierline check`, `language: rust`, installed from crates.io at the
  version of the tagged tree), so a repo adds it with `repo:` and `rev:` and writes no local hook.
- A test runs the hook with `prek try-repo` and checks that the pinned version equals `Cargo.toml`.

## Skipped

- The README keeps the `local` hook until the first release that holds the hook exists; then it shows the `repo:` and
  `rev:` form.
- `needs` and `svgward` hooks are in their own repos.
