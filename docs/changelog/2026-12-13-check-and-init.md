# claude/check-and-init

## What changed

- New: `tierline init [DIR] [--kind tool|library|desktop-app|notes]` writes the smallest setup that passes
  `tierline check` into a git repository that has none of it, and changes no file that is there.
- This repo checks itself again: `tool` in `dev-flow.toml`, a `dev-flow` hook, and CI steps with the pinned published
  version and with the code under test.
- Fix: the methodology said no command reads `prepare`, `offline` and `[placement]`; the three commands of those names
  print them. It also said `check` compares the kind in `AGENTS.md` with the one in `dev-flow.toml`; it does not.

## Skipped

- `init` for the deployed kinds: they need a smoke recipe and a `deploy-*` tag.
- The required check names are not read in CI (`--required-file`), so that part of the `ci` rule stays `unknown`.
