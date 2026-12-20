# Changelog

Released versions. What is not released yet is in `docs/changelog/`, one file per landed branch.

## [0.6.0] - 2026-12-20

Breaking: the Rust API of `evocaslab-tierline-core` has new public fields (`flow::FlowFile` `tiers`, `gate` and
`check`; `record::Record` `shadow`), so code that builds these structs literally stops compiling; add the fields. Older
releases refuse a `dev-flow.toml` with `[gate]` or `[check]`.

### Added

- `tierline run --fix`: a hook that rewrote files runs once more and passes if it then passes and changes nothing; the
  changed paths are listed.
- `tierline ci [DIR] [--check]` writes `.github/workflows/tierline.yml` from `dev-flow.toml` (a `landing` job and a
  scheduled `nightly` job); `proof` counts that `nightly` job.
- `tierline plan [DIR] --base REF [--json]` picks the narrowest safe `[[gate.scopes]]` for the diff since a base,
  and the full gate on an unmapped or protected path. It only reports.
- `tierline shadow` says per zoned hook whether the shadow-mode records allow `mode = "enforce"`; `check` refuses
  `enforce` for a zoned hook that no blocking periodic tier covers.
- `tierline init --profile standard`: a setup without the house documents and the Atlas model.
- `[check] skip` in `dev-flow.toml` and `--skip`: rules to leave out.
- The docs site: its own search, heading links, a share button, highlighted and copyable code blocks, `llms.txt`,
  `sitemap.xml`, a `404.html`, and reference pages moved from the README.

### Changed

- `proof` counts a nightly run of the main branch started by hand (`workflow_dispatch`) as well as a scheduled one,
  and `t4` warns when no scheduled run is in the saved record. Save the runs with
  `gh run list --branch main --status completed`.
- `proof` judges a `release-cut` recipe as it does `release`, when the justfile has no `release`.
- `check` no longer calls the dev-flow model old after a workflow commit that leaves its structure alone.

## [0.5.0] - 2026-12-18

Breaking: the Rust API of `evocaslab-tierline-core` has new public fields (on `flow::FlowFile`, `record::Record`,
`select::Request`, `select::Selection` and `shard::Request`), so code that builds these structs literally stops
compiling; add the fields. A `full-on` pattern that cannot be read is now refused (it made a full run before). Older
releases refuse a `dev-flow.toml` with the new keys.

### Added

- `tierline run --tier T` runs the hooks of the gate one call each, stops at the first red or at twice the limit,
  records the result with each hook's seconds, and does not run a tree with a recorded full pass again.
- `tierline run --shards N` or `--budget S` runs shards side by side, with a log for each hook; the first red stops
  the others.
- `[run.locks]` in `dev-flow.toml` keeps hooks that must not run side by side in one shard. A group also holds between
  `run`s in different worktrees of one repo: the second one waits and says who holds the lock, and the wait is not
  counted.
- `[select]` takes `unmapped`, `mode` and `[select.zones.<name>]`. `select` reports `would_skip` and skips a zoned
  hook only under `mode = "enforce"`; new flag `select --shadow`.
- `[periodic.<name>]` declares a periodic tier: `record add` and `record check` take its name as `--tier`, and `proof`
  judges it.
- `record add --hooks FILE` keeps what each hook did, and `shard --times-from-records N` takes each hook's median of
  the last N passes from the records.
- `tierline flaky` reports hooks that failed and later passed on unchanged trees.
- `[select.narrow] cargo = [...]` narrows a listed cargo hook to the changed workspace members and their dependents:
  `select` adds the `--package` arguments as `narrowed`, and `run --base` hands them to the hook in
  `TIERLINE_PACKAGES` and records the hook as deferred.

### Changed

- `tierline run` orders hooks fail-first from the tier records (`--order config` keeps the config order);
  `select --order fail-first` and `shard --order fail-first` do the same for their commands.
- `tierline init` writes a `q-check` recipe that calls `tierline run --tier landing`, and `wiring` accepts a CI job or
  a landing recipe that does.

## [0.4.0] - 2026-12-18

Breaking: the Rust API of `evocaslab-tierline-core` has new public fields (`Evidence.records`, `FlowFile.full_on`), so
code that builds these structs literally stops compiling; add the two fields. The command line, `tierline.toml` and
`dev-flow.toml` keep working as before.

### Added

- `tierline select [DIR] --base REF` names the pre-commit hooks that the changes since the merge base need, and prints
  the commands that run them as JSON. `dev-flow.toml` accepts `[select] full-on`, paths whose change runs every hook.
- `tierline record` keeps tier records as git notes (`add`, `check`, `merge`), and `tierline proof --records` judges
  recorded times and deferred hooks by them. A clone that has records and no `--records` gets `deferred: unknown`.
- `tierline shard` splits the hooks into shards by their measured seconds and prints each shard with its command.
- `tierline time` takes `--limit S`, `--spent S`, `--warn-only`, `--keep-if-exists FILE` and `--long TEXT=S`, for a
  script that has its own limits or times one run in several steps.

### Changed

- The release checks refuse a wrong version number: the tag, the changelog section, a `Breaking:` line, the names of
  the command-line surface and `cargo semver-checks`.

### Fixed

- `tierline check` counts a hook or recipe line that runs a Playwright script as an end-to-end run.
- `tierline check` says that a tier line has nothing in backticks, not only that it maps to nothing.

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
