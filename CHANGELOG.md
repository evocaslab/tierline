# Changelog

Released versions. What is not released yet is in `docs/changelog/`, one file per landed branch.

## [0.3.3] - 2026-12-17

### Added

- `tierline time` can leave waits out of the counted seconds: `--wait-log FILE` with `--wait-open TEXT` and
  `--wait-done TEXT`, and `--wait-queue DIR`. Without these flags nothing changes.
- `tierline time --result FILE` writes one JSON object: counted, wall and waited seconds, whether the run was stopped,
  and the slowest step.

### Fixed

- `tierline check` no longer calls the dev-flow model old after a commit that only moves a `name==X.Y.Z` pin inside a
  workflow `run:` command.

## [0.3.2] - 2026-12-17

### Added

- `tierline check --skip RULE` (repeatable) leaves a rule out of the run and of every output format, so a repo that does
  not follow one house rule can still use the others. An unknown name exits 2.
- The GitHub release carries one binary archive per target (Linux gnu and musl, macOS, Windows), with checksums and
  build attestations, for `cargo binstall`.

### Changed

- The docs site uses a wider layout on wide screens.

## [0.3.1] - 2026-12-14

### Added

- `load-fair = true` in `dev-flow.toml` (default `false`) makes `tierline time` count load-fair seconds on a machine
  loaded above its CPU count. 0.3.0 refuses the key. A time-limit stop names the slowest step.
- `tierline check --format ommascore [--subject NAME]` prints one `check-result/1` record per rule, for
  `ommascore verdict`.

### Changed

- New mark, three slanted columns with a check, replaces the three chevrons. The README logo is animated, on GitHub,
  PyPI and crates.io, and the README shows "uses" badges.
- The docs site has a menu and pages: try the check, get started, the method and the gate tiers.

## [0.3.0] - 2026-12-13

The first publication of 0.2.1 failed (a transient signing-service error in its PyPI step), so this release was
prepared to hold what 0.2.1 held; 0.2.1 was published afterwards.

- New: `tierline init [DIR] [--kind K]` writes the smallest setup that passes `tierline check` into a git repository.
- Fix: the logo and links of the README on PyPI and crates.io are absolute URLs of the release tag.

- New: `tierline placement`, `tierline offline` and `tierline prepare` print the `[placement."<action>"]` rows, `offline`
  and `prepare` of `dev-flow.toml` (`--dir`, `--json`).
- New: a `tierline` hook in `.pre-commit-hooks.yaml`, so a repo adds it with `repo:` and `rev:` and writes no local hook.
  prek builds it from that `rev`. Upstream pre-commit cannot install it (the repo is a Cargo workspace with no root
  package): use the `local` hook of the README there.
- Fix: the model's age check ignores commits that only move versions or SHA pins (action refs, hook `rev`,
  `additional_dependencies`), and counts a staged model change as current.
- The brand kit declares five animations and two new colour roles, `mark-idle` and `mark-fail`.

## [0.2.1] - 2026-12-11

Published after a re-run; 0.3.0 holds the same changes.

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
