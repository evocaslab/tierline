# Instructions for AI agents

dev-flow: @KIND@

The development flow is in [docs/dev-flow.md](docs/dev-flow.md) and `dev-flow.toml`. Change them with the hooks,
recipes or workflows they describe.

- T0 commit: the `pre-commit` hooks, run by `git commit`. T1 push: none. T2 landing: `just q-check` on the branch
  merged with the main branch. T3 after merge: none. T4 nightly: none.
- Changelog: a user-visible change adds a line to `CHANGELOG.md` or a `changelog:` line in its commit message.
- A failed check is fixed at its cause, never skipped.
