# Instructions for AI agents

Keep `ARCHITECTURE.md` current: a change that adds or removes a container, store, external system or state updates it
and its "Reviewed against the code on" date in the same commit (a stub says "Not yet reviewed." until a person has read the code).

Keep this project simple, readable and easy to extend. Prefer the smallest change that solves
the task; do not refactor outside its scope unless asked.

This file holds what binds work in this repo.

- The README is the front door: it starts with how to run the repo, stays a front page of at most 100 lines, and it or the page it links (`docs/usage.md` for commands) is updated in the same commit as any change to a command, recipe, config key, check or layout; run its Quick start once before landing.

## Read when

| Task | Read |
| --- | --- |
| Branching, landing | "Git flow" below |
| The tiers and what runs in each | [docs/dev-flow.md](docs/dev-flow.md) |
| Layout and boundaries | [ARCHITECTURE.md](ARCHITECTURE.md) |
| Backlog, chores, changelog, decisions | [docs/README.md](docs/README.md) |
| Delegating to subagents | [docs/agents/subagents.md](docs/agents/subagents.md) |
| Releasing | [docs/RELEASING.md](docs/RELEASING.md) |

## Workflow

1. Never edit on `main`: work in a branch inside a worktree (below). Read-only questions need no branch.
2. Read the relevant code and tests before editing.
3. Make the narrowest change, with tests for changed behavior.
4. Track work in HQ's backlog ("Tasks live in HQ" below): every request not finished in the same session, and
   every follow-up you leave for later, is filed there at once.
   Questions for the maintainer are `maintainer-question` GitHub issues, asked with `just docs-questions-ask`;
   do not stop for them (take the safe, reversible option meanwhile and say so in
   the question).
   A step only the maintainer can do (deploy, publish, login) is a `manual-action` issue
   (`just docs-actions-add`, list with `just docs-actions`), never only a line in chat.
5. `just q-fast` while editing; `just q-check` (the full gate) before calling it done.
6. Land (below) and report what landed and which checks ran.

## Code rules

- Checks run in their strictest mode (ruff `ALL`, basedpyright `all` + `failOnWarnings`, pytest strict options and
  `filterwarnings = ["error"]`, shellcheck `enable=all`). Fix, don't silence: fix the code, then make the types
  stricter, then restructure; only then suppress one line with a rule code and a reason, or turn a rule off in config
  with a commented reason. Never a bare `# noqa` or `# type: ignore`, a `cast`, a skipped test, a lowered threshold,
  `continue-on-error` or `|| true` on a check.
- Dependencies resolve with a 7-day cooldown (`[tool.uv] exclude-newer = "7 days"`); an urgent fix gets
  `exclude-newer-package` after reading its advisory. Never commit a secret: the gitleaks hook stops it, a real hit
  is rotated.
- **Needs**: `needs.yaml` states what the repo needs per context (tools, services, network); add a new need in the
  same commit that introduces it. Never copy a pinned version into it.
- **Privacy**: this repo is meant to become public. Generic code and fixtures only: no names, paths, machine names
  or data of any other private project, in files or commit messages.
- **Offline**: no network access in the tool; no HTTP client is a dependency
  ([D-261224](docs/decisions/D-261224-tierline-holds-offline-checks-only.md)).
- Changelog: a user-visible change adds a line under `## [Unreleased]` in `CHANGELOG.md` or a `changelog:` line in
  its commit message (`changelog: none` for an internal change).
- Change repo files with the Edit and Write tools, never `cat >`, `sed -i` or a heredoc through Bash: the command guard
  denies them and every denial costs a turn. For a change in many files, Write a script and run it.
- Conformance: edit-rule-present, dev-flow
- Development flow: this repo has its tiers in [docs/dev-flow.md](docs/dev-flow.md) and `dev-flow.toml`, its path in the Atlas model
  `docs/architecture/dev-flow/`. Change them with the hooks, recipes or workflows they describe.
  dev-flow: tool
- T0 commit: the `pre-commit` hooks, run by `git commit`. T1 push: `just q-gate-bg`, advisory. T2 landing:
  `just q-check` on the branch merged with `origin/main`. T3 after merge: none. T4 nightly: `just q-nightly`, run by the `nightly` job of the `tierline` workflow (generated: `tierline ci`).
- A refusal at commit or landing is fixed at its cause on the branch, then run again. Never `--no-verify` or `SKIP=`,
  never a hand-written push to main; a weakened gate needs a `Gate-change:` line.
- WIP is committed and pushed to the work branch too. An unlanded or WIP branch merges `origin/main` first, then
  continues, and lands only by the dev flow.

## Slow tests

Every full run prints the slowest tests: pytest `--durations=10 --durations-min=1.0` (in `pyproject.toml`) and nextest
`slow-timeout` (in `.config/nextest.toml`). Do not raise them to hide a slow test;
fix the test or file a backlog item.

## Gate integrity

- Never weaken a gate to get green: no skipped, `xfail`ed or deleted tests, removed assertions, raised timeouts,
  `--no-verify`, or bare suppressions, unless the commit carries a `Gate-change: <reason>` line.
- Run `just q-integrity` on the branch before landing.

## Commands

`just` lists every recipe. While editing: `just q-fast`; before calling it done: `just q-check` (the full gate, which
records a pass `just q-passed` checks); before landing: `just q-integrity`. The other gate stages, secrets, backlog,
questions, chores and setup recipes are in [docs/agents/commands.md](docs/agents/commands.md). markdownlint (a prek hook)
needs Node.js on PATH.

## Git flow

```bash
git fetch origin
git worktree add -b <type>/<short-name> .claude/worktrees/<short-name> origin/main
```

- Commits are Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`).
- Branches: `feat/…`, `fix/…`, `chore/…`, `docs/…`. Worktrees stay in `.claude/worktrees/` (gitignored).
- Push every commit right away; work in progress goes to the work branch only. Never leave `main` ahead of
  `origin/main`.
- Land when the gate is green, only by the T2 step of the development flow, which merges `origin/main` first and
  gates the merged tree; then remove the worktree and run `just git-cleanup --delete`.
- Do not land, and ask instead, when the user wants to review first or asked for a PR, the gate
  fails, a merge conflict was not trivial, or the change is hard to undo (data, secrets, CI, deploy).

## Layout

- The root `pyproject.toml` holds only shared Python tooling for `scripts/`; their tests live in `tests/`.
- `justfile` imports one module per area from `just/<module>.just`; recipes are `<prefix>-<action>`
  with a one-line comment above. Longer shell goes to `scripts/<module>/`.

| Prefix | Group | Module | Area |
| --- | --- | --- | --- |
| `q-` | `quality` | `quality.just` | lint, types, tests, the gate |
| `git-` | `git` | `git.just` | branch and worktree housekeeping |
| `dev-` | `dev` | `library.just` | `dev-run`, `dev-build`, `dev-wheel`: run and build the binary and the wheel |
| `docs-` | `docs` | `docs.just` | maintainer questions and actions, chores, docs site |
| `setup-` | `setup` | `setup.just` | machine setup, check, upgrade, uv pins |
| `cc-` | `claude` | `claude.just` | n/a stubs: Claude Code sessions are started from HQ |
| `release-` | `release` | `release.just`, `library.just` | release checks (`release-check`) and the release tag (`release-cut`) |

A new area gets a new module, prefix and group, an `import` in `justfile`, and a row here. Scripts are
bash 3.2 compatible (`set -euo pipefail`, usage header, executable bit); Python helpers are uv scripts
(`#!/usr/bin/env -S uv run --script`, PEP 723), never bare `python3`.

## Releases

SemVer; the version is `[workspace.package] version` in `Cargo.toml`; a release is a `v*` tag cut from a green
`main` by `just release-cut` ([docs/RELEASING.md](docs/RELEASING.md)); `just release-check` fails when the tag
differs from the version, the tree is dirty or the tag exists. Tagging and publishing are the maintainer's steps.

## Rust

The code is a cargo workspace in `crates/`; the uv/Python part (`scripts/`, `tests/`) is repo tooling only. Where this section differs from the
text above, it wins.

- `crates/tierline-core/` (package `evocaslab-tierline-core`: the rules, no IO) and `crates/tierline/` (package
  `evocaslab-tierline`: the binary). Never put IO into core.
- Lints live in the root `Cargo.toml` `[workspace.lints]` and every member has `[lints] workspace = true`; no
  `#![deny]`/`#![allow]` at crate roots. Suppress with `#[expect(lint, reason = "...")]` only. Production code has no
  `unwrap`, `expect`, `panic`, `println!`; the binary writes through `writeln!`.
- Versions and features are declared once in `[workspace.dependencies]`; members write `dep.workspace = true`.
  `Cargo.lock` is committed and every command uses `--locked`. `rust-toolchain.toml` pins the compiler;
  `rust-version` equals its minor.
- The gate runs `cargo fmt --check`, clippy `-D warnings`, `cargo doc`, `cargo nextest` plus doc tests and
  `cargo deny check` (needs the network for the advisory database). Hooks: `rust-fmt` and `rust-clippy` on commit,
  the rest on push.
- Slow tests: `.config/nextest.toml` sets `slow-timeout` and shows slow tests in the final status (rule: "Slow tests"
  above); do not raise it to hide a slow test.
- Releases: `just release-check` compares the tag with `[workspace.package] version` in `Cargo.toml`.
- Run the gate as a background job with `just q-gate-bg` and read it with `just q-gate-result`, never a hand-rolled
  `just q-check > log; tail` chain.

## Tasks live in HQ

This repo keeps no `docs/backlog/B-*.md` files: its tasks live in HQ's backlog (`backlog_repo.source = hub`,
exported at `853dbf395e3753b5a63ce0dc476de77a5351c189`). Pick, claim, note, file and close them with the `hq` MCP (`backlog_next`,
`backlog_file`, `backlog_done`) or `hq backlog`; the `no-backlog-files` hook refuses an item file. The old
text of an item: `git show 853dbf395e3753b5a63ce0dc476de77a5351c189:docs/backlog/<id>.md`. Practice:
[tasks-in-hq](https://github.com/evocaslab/hq/blob/main/practices/tasks-in-hq.md).
