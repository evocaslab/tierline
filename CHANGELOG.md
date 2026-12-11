# Changelog

Released versions. What is not released yet is in `docs/changelog/`, one file per landed branch.

## [0.2.1] - 2026-12-11

- Fix: the model's age check ignores commits that only move versions or SHA pins (action refs, hook `rev`,
  `additional_dependencies`), and counts a staged model change as current.

## [0.2.0] - 2026-12-11

- New: `tierline proof` (does the flow hold) and `tierline stats` (landing cost from a ships log).
- New: `[diagram] current-by` in `dev-flow.toml` names a hook that keeps the model current, instead of the commit-date rule.
- The method behind the rules is in `docs/methodology/`.

## [0.1.3] - 2026-12-10

- The first release with both crates on crates.io.

## [0.1.2] - 2026-12-10

- Published to PyPI; on crates.io only `evocaslab-tierline-core`.

## [0.1.1] - 2026-12-10

- The release workflow installs `just` before its tests; 0.1.0 was tagged but never published.

## [0.1.0] - 2026-12-10

- First version: `check`, `budget`, `time`, `backlog-files` and `agent-help`; `--json` shapes carry `schema_version`.
