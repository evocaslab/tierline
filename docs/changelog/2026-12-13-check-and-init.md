# claude/check-and-init

## What changed

- New: `tierline init [DIR] [--kind tool|library|desktop-app|notes]` writes the smallest setup that passes
  `tierline check` into a git repository that has none of it, and changes no file that is there.
- This repo checks itself again: `tool` in `dev-flow.toml`, a `dev-flow` hook, and CI steps with the pinned published
  version and with the code under test.
- Fix: the methodology said no command reads `prepare`, `offline` and `[placement]`; the three commands of those names
  print them. It also said `check` compares the kind in `AGENTS.md` with the one in `dev-flow.toml`; it does not.
- Fix: PyPI and crates.io showed broken images and links. Their README is now `README.registry.md`, a copy that
  `dossier registry --write` makes with absolute URLs of the release tag; the README's top block is dossier's
  masthead, and a `dossier` hook refuses a stale copy.

- Fix: the shipped `tierline` hook installed itself from crates.io at this tree's version, so the gate failed from a
  version bump until that version was published. It is now built from the checked-out `rev`.

## Skipped

- `init` for the deployed kinds: they need a smoke recipe and a `deploy-*` tag.
- The required check names are not read in CI (`--required-file`), so that part of the `ci` rule stays `unknown`.
