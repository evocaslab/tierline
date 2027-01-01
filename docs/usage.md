# Get started

Install `tierline`, set up a repository and read its commands. Overview: [README](../README.md).

In practice: you have decided which checks run at commit, before a merge and on a schedule, and you want to be told
when the repository no longer does that, for example when the pre-merge recipe was emptied or the hook removed.
`tierline check` reads the repository's files and names what is broken. It does not lint or test your code. It is for
people who keep that flow in git, with `AGENTS.md`, `dev-flow.toml`, `just` and pre-commit style hooks
([when not to use it](../WHY.md#when-not-to-use-it)).

## Install

You need `git`, and [uv](https://docs.astral.sh/uv/). The
[PyPI package](https://pypi.org/project/evocaslab-tierline/) `evocaslab-tierline` holds the compiled binary, for Linux
(x86-64 and arm64), macOS (Intel and Apple silicon) and Windows (x86-64):

```bash
uv tool install evocaslab-tierline
tierline --version    # proves it works: prints the version
```

To see what it reports, run it in the root folder of any git repository (a subfolder is judged as if it were the whole
repository). It writes nothing:

```bash
tierline check        # one line per broken rule, exit 1
```

A repository that was never set up for it fails on every missing part. Some of the lines:

```text
dev-flow agents: no AGENTS.md
dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml
dev-flow changelog: AGENTS.md has no changelog rule
dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`
```

The word before the colon is the rule: `tierline explain wiring` says why it exists and how to fix it. Next:
[start a repository](#start-a-repository), or [add it to one that has a setup](#add-it-to-a-repository-that-has-a-setup).

Or build it from crates.io with `cargo install --locked evocaslab-tierline`; that needs Rust 1.100 or newer.
The setup under [Start a repository](#start-a-repository) also needs [just](https://just.systems/) and
[prek](https://prek.j178.dev/) (or [pre-commit](https://pre-commit.com/)). With uv:

```bash
uv tool install rust-just
uv tool install prek
```

Each [release](https://github.com/evocaslab/tierline/releases) also carries the wheels, the sdist, `SHA256SUMS` and
build-provenance attestations.

To run the check as a commit hook: [hook setup](reference/setup.md#as-a-hook).

## Start a repository

`tierline init` writes a setup that passes `tierline check` into a git repository. `--profile standard` is the smaller
one and the easier start:

```bash
git init -b main demo && cd demo
tierline init --profile standard   # --kind tool (default), library, desktop-app or notes
prek install                       # or: pre-commit install
git add -A && git commit -m "chore: set up the development flow"
tierline check                     # names no broken rule, exit 0
just q-check                       # runs tierline run --tier landing
```

The generated `q-check` needs `tierline` and `prek` on PATH, even if you use `pre-commit` for commits.
`check` also prints `skipped` lines for the two rules this profile turns off, and `unknown` and `not run` lines for what
it could not read or was not given, such as the names of the required checks. Those do not change the exit code, except
that `--strict` exits 2 on an `unknown` one.

To see it catch something, replace the line `tierline run --tier landing` in the generated `justfile` with `true` and
run `tierline check` again. It exits 1 and prints:

```text
dev-flow tiers: T2: `just q-check` does nothing (only true, `:`, echo), so it gates nothing
```

Put the line back. So far the gate runs one hook, `tierline check` itself. Put your own checks beside it, under `hooks:` in
`.pre-commit-config.yaml`; `just q-check` then runs them too and stops at the first that fails:

```yaml
      - id: tests
        name: tests
        language: system
        entry: just test        # your own command
        pass_filenames: false
        always_run: true
        stages: [pre-push]      # not at every commit; the gate runs it all the same
```

Keep any project-specific fixers before the [gate](reference/gate.md#run-the-gate) and coverage reports after it in the recipe.

`tierline init` writes `AGENTS.md`, `dev-flow.toml`, `.pre-commit-config.yaml` (the `dev-flow` hook), a `justfile` with
the landing gate `q-check` and a `release` recipe, and `.github/workflows/dev-flow.yml`. Without `--profile standard` it
also writes `docs/dev-flow.md` and a small model of the flow in `docs/architecture/dev-flow/`. The check then refuses a
commit that changes the hooks but not that model, so describe a new hook there, for example in `elements/t0.yaml`, in
the same commit.

`init` needs `git`; `check` reads the `justfile` with `just`. `init` changes no file: when one of these (or a
`Justfile`, `.justfile` or `.pre-commit-config.yml`) is there, it lists them and writes nothing. The hook and the workflow pin the
version of the binary that wrote them, so that version has to be on PyPI for them to install. The deployed kinds
(`web-app`, `bot`, `client-app`, `static-site`) need a smoke recipe and a `deploy-*` tag, and are set up by hand.

### Adopt existing hooks

Run `tierline adopt` in a git repository with a pre-commit config and a justfile to preview the changes.
`tierline adopt --write` creates `dev-flow.toml` and refuses to overwrite an existing one. It uses the kind
from `AGENTS.md` or defaults to `tool`. T0 is `git commit` when existing hooks run at commit time. T2 uses the
first available recipe in order of preference, `q-check`, `check`, `gate`, then `ci`. If none exists, the
command reports the gap and leaves T2 for you to set.

The command appends the pinned `dev-flow` hook only when `repos:` is the last top-level key and its list
can safely be extended. Otherwise it prints the item to insert by hand. It leaves existing hooks, comments,
recipes, instructions and workflows intact. Run `tierline check` afterwards to verify the tier descriptions
and changelog rule in `AGENTS.md`, the release recipe and the [gate wiring](reference/setup.md).

### Add it to a repository that has a setup

`init` refuses when a `justfile`, an `AGENTS.md` or a hook config is already there. Where `adopt` does not do enough,
let `init` write into an empty repository beside yours, and copy from that:

```bash
git init ../tierline-setup
tierline init ../tierline-setup --profile standard   # five files, no flow page and no model
```

1. Copy `dev-flow.toml` (unless `adopt` wrote one) and `.github/workflows/dev-flow.yml`.
2. Add the `dev-flow` hook to your `.pre-commit-config.yaml`, the `q-check` and `release` recipes to your `justfile`,
   and the lines of `AGENTS.md` to yours. If your gate or release recipe has another name, keep it and name the gate as
   `T2` in `dev-flow.toml` and `AGENTS.md`.
3. Run `tierline check` until it names no broken rule, then commit.

## Use

```bash
tierline init [DIR] [--kind K] [--profile standard]   # a setup that passes check, into a repository without one
tierline adopt [DIR] [--dry-run | --write]  # preview or apply a setup from existing hooks and just recipes
tierline ci [DIR]                      # write .github/workflows/tierline.yml from dev-flow.toml
tierline ci --check                    # write nothing, exit 1 when that workflow is not current
tierline check [DIR]                   # one line per broken rule, exit 1; --warn, --strict, --json, --skip RULE=REASON
tierline rules [DIR]                   # every rule of check, on or off
tierline explain tiers                 # one rule: what, why, bad and good example, fix, basis
tierline check --base origin/main --required-file rules.json   # also judge the changelog and the required checks
tierline check --format ommascore      # one check-result/1 record per rule, for `ommascore verdict`
tierline check --latest 0.7.0          # also fail a tierline pin that is behind this release, which you look up
tierline select --base origin/main     # the hooks the changes need, and the commands that run them (JSON)
tierline shard --times times.jsonl --budget 420 --cores 16   # split the hooks into shards by their measured time
tierline run --tier landing                            # run the gate hook by hook, record the result
tierline run --tier push --fix                         # a fixer's changes are no failure; lists the changed files
TIERLINE_HOOK_CACHE=1 tierline run --tier landing      # skip a hook that passed on this content, index and commit
tierline record add --tier landing --result pass       # a tier record as a git note on HEAD
tierline record check HEAD --tier landing              # exit 0 when the records prove a pass of the tree
tierline record merge refs/notes/remotes/origin/tierline   # join the fetched records with the local ones
tierline shadow                        # may the zones that only report be enforced; exit 1 until all may
tierline budget landing                # the tier's time limit in seconds (dev-flow.toml over the defaults)
tierline placement [--dir D] [--json]  # the [placement."<action>"] rows of dev-flow.toml, one line per action
tierline offline                       # true or false: dev-flow.toml's offline
tierline prepare                       # the prepare command lines of dev-flow.toml
tierline version release [DIR]         # the version of the `release` part of versions.yaml, at --ref (origin/main)
tierline time --tier commit -- CMD     # run CMD; warn over the limit, stop it and all it started past twice the limit
tierline backlog-files --staged        # refuse backlog item files in a repository that keeps them elsewhere
tierline proof [DIR] --nightly-runs nightly.json --runs runs.jsonl   # is the flow really followed here; exit 1
tierline proof [DIR] --nightly-runs nightly.json --records           # the same, timed by the tier records
tierline stats [DIR] --log ships.jsonl --since 2026-12-01            # releases, deploys and landing speed
tierline flaky --since 2026-12-01 --json                            # hook failures followed by a same-tree pass
tierline agent-help                    # one page for agents: commands, exit codes, JSON shapes
```

The rules of `check`, the generated CI workflow, a smaller `init` profile and the hook forms are in
[setup and rules](reference/setup.md).

The longer reference:

- [Running the gate](reference/gate.md): run only the hooks a change needs (`select`, zones, narrowed cargo
  hooks, periodic tiers), `run`, fail-first order, locks and shards.
- [Tier records and verdicts](reference/records.md): records as git notes, what counts as proof, and
  `check --format ommascore`.
- [Time limits](reference/time-limits.md): a loaded machine, waits that do not count, a caller with its own
  limits.

## Use with AI agents

A coding agent can check a repository with `tierline check --json` (each object carries `schema_version`);
`tierline agent-help` prints the commands, the exit codes and the JSON shapes. The skill [`skills/tierline/SKILL.md`](../skills/tierline/SKILL.md) (it needs `tierline` 0.1.0 or newer on `PATH`):

```bash
npx skills add evocaslab/tierline
```

Agents read `AGENTS.md` for the rules of this repo.
