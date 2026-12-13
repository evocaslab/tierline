# tierline

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/generated/lockup-dark.svg">
  <img alt="tierline: every gate tier wired, timed and checked" src="brand/logo-full.svg" width="300">
</picture>

A command-line check of a repository's development flow: tiers from the commit to the periodic run, their time
budgets and the gate wiring.

## Install

The [PyPI package](https://pypi.org/project/evocaslab-tierline/) `evocaslab-tierline` holds the compiled binary:

```bash
uv tool install evocaslab-tierline
```

Or build it from crates.io with `cargo install --locked evocaslab-tierline`.

Each [release](https://github.com/evocaslab/tierline/releases) also carries the wheels, the sdist, `SHA256SUMS` and
build-provenance attestations.

As a prek or pre-commit hook, with the version pinned:

```yaml
repos:
  - repo: local
    hooks:
      - id: dev-flow
        name: dev-flow
        language: python
        entry: tierline check
        additional_dependencies: ["evocaslab-tierline==0.3.0"]
        pass_filenames: false
```

## Start a repository

`tierline init` writes the smallest setup that passes `tierline check` into a git repository:

```bash
git init -b main demo && cd demo
tierline init                 # --kind tool (default), library, desktop-app or notes
prek install                  # or: pre-commit install
git add -A && git commit -m "chore: set up the development flow"
tierline check                # prints no broken rule, exit 0
```

It writes `AGENTS.md`, `dev-flow.toml`, `.pre-commit-config.yaml` (the `dev-flow` hook), a `justfile` with the landing
gate `q-check` and a `release` recipe, `.github/workflows/dev-flow.yml`, `docs/dev-flow.md` and a small model in
`docs/architecture/dev-flow/`. It needs `just` and `git`. It changes no file: when one of these (or a `Justfile`,
`.justfile` or `.pre-commit-config.yml`) is there, it lists them and writes nothing. The hook and the workflow pin the
version of the binary that wrote them, so that version has to be on PyPI for them to install. The deployed kinds
(`web-app`, `bot`, `client-app`, `static-site`) need a smoke recipe and a `deploy-*` tag, and are set up by hand.

## Use

```bash
tierline init [DIR] [--kind K]         # the smallest setup that passes check, into a repository without one
tierline check [DIR]                   # one line per broken rule, exit 1; --warn, --json
tierline check --base origin/main --required-file rules.json   # also judge the changelog and the required checks
tierline budget landing                # the tier's time limit in seconds (dev-flow.toml over the defaults)
tierline placement [--dir D] [--json]  # the [placement."<action>"] rows of dev-flow.toml, one line per action
tierline offline                       # true or false: dev-flow.toml's offline
tierline prepare                       # the prepare command lines of dev-flow.toml
tierline time --tier commit -- CMD     # run CMD; warn over the limit, stop it and all it started past twice the limit
tierline backlog-files --staged        # refuse backlog item files in a repository that keeps them elsewhere
tierline proof [DIR] --nightly-runs nightly.json --runs runs.jsonl   # is the flow really followed here; exit 1
tierline stats [DIR] --log ships.jsonl --since 2026-12-01            # releases, deploys and landing speed
tierline agent-help                    # one page for agents: commands, exit codes, JSON shapes
```

| Rule of `check` | What it asks |
| --- | --- |
| `agents` | `AGENTS.md` and `dev-flow.toml` name the repo kind and link the flow |
| `tiers` | each tier names a recipe, hook or workflow that exists; heavy e2e is not in the landing tier |
| `release` | a shipping repo has its release recipe and tag; a deployed one a smoke recipe too |
| `changelog` | a changelog rule, and with `--base` an entry for a user-visible change |
| `diagram` | the dev-flow model exists, is current (by commit dates, pin-only commits aside, or by the hook of `[diagram] current-by`) and passes `atlas check` (unknown without the binary) |
| `ci` | the workflows exist and the required checks are jobs of the landing tier |
| `no-vendored` | no copied check script, and no script or config whose header comment says it is a copy |
| `wiring` | the hook and the CI job that run the check exist, can fail (no `--warn`, no `SKIP`) and pin the `tool` version of `dev-flow.toml` |

The method behind the rules, what each command enforces, and the formats of the files `proof` and `stats` read:
[the development flow](docs/methodology/dev-flow.md) and [the gate tiers](docs/methodology/gate-tiers.md).

Everything works offline. `--required-file` takes the JSON of GitHub's "rules for a branch", fetched by the caller.
`TIERLINE_ATLAS_BIN` names the atlas binary.

## Use with AI agents

A coding agent can check a repository with `tierline check --json` (each object carries `schema_version`);
`tierline agent-help` prints the commands, the exit codes and the JSON shapes. The skill [`skills/tierline/SKILL.md`](skills/tierline/SKILL.md) (it needs `tierline` 0.1.0 or newer on `PATH`):

```bash
npx skills add evocaslab/tierline
```

Agents read `AGENTS.md` for the rules of this repo.

## Run from source

```bash
just setup-all        # tools and hooks (needs rustup; cargo-nextest and cargo-deny via `cargo install --locked`)
just dev-run --help   # cargo run
just dev-build        # release build of the workspace
just dev-wheel        # the PyPI wheel of this platform, in dist/
```

## Develop

```bash
just q-fast      # edit loop: fmt, clippy, ruff, ty on changed files
just q-check     # full gate: fmt, clippy -D warnings, doc, nextest + doc tests, cargo-deny, script checks
just q-clippy    # clippy only; q-test runs the tests, q-deny the supply-chain check (network)
just q-bulwark   # static security scan with ommascan; set BULWARK_RULES to its rules folder
just release-check   # on a clean main: the tag equals the `version` in Cargo.toml
```

- Rules for changes: [AGENTS.md](AGENTS.md). The flow: [docs/dev-flow.md](docs/dev-flow.md).
- Layout: [ARCHITECTURE.md](ARCHITECTURE.md). Releasing: [docs/RELEASING.md](docs/RELEASING.md).
- Needs (tools and network): [needs.yaml](needs.yaml).

## License

MIT or Apache-2.0, at your option: [LICENSE](LICENSE).
