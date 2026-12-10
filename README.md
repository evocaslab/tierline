# tierline

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/generated/lockup-dark.svg">
  <img alt="tierline: every gate tier wired, timed and checked" src="brand/logo-full.svg" width="300">
</picture>

A command-line check of a repository's development flow: tiers from the commit to the periodic run, their time
budgets and the gate wiring.

## Install

Each [release](https://github.com/evocaslab/tierline/releases) carries wheels that hold the compiled binary, an sdist,
`SHA256SUMS` and build-provenance attestations. The PyPI package name is `evocaslab-tierline`; it is not on PyPI yet,
so until then download the wheel of your platform from the release and install it:

```bash
uv tool install ./evocaslab_tierline-0.1.1-*.whl
```

As a prek or pre-commit hook, with the version pinned (once the package is on PyPI):

```yaml
repos:
  - repo: local
    hooks:
      - id: dev-flow
        name: dev-flow
        language: python
        entry: tierline check
        additional_dependencies: ["evocaslab-tierline==0.1.1"]
        pass_filenames: false
```

## Use

```bash
tierline check [DIR]                   # one line per broken rule, exit 1; --warn, --json
tierline check --base origin/main --required-file rules.json   # also judge the changelog and the required checks
tierline budget landing                # the tier's time limit in seconds (dev-flow.toml over the defaults)
tierline time --tier commit -- CMD     # run CMD; warn over the limit, stop it and all it started past twice the limit
tierline backlog-files --staged        # refuse backlog item files in a repository that keeps them elsewhere
tierline agent-help                    # one page for agents: commands, exit codes, JSON shapes
```

| Rule of `check` | What it asks |
| --- | --- |
| `agents` | `AGENTS.md` and `dev-flow.toml` name the repo kind and link the flow |
| `tiers` | each tier names a recipe, hook or workflow that exists; heavy e2e is not in the landing tier |
| `release` | a shipping repo has its release recipe and tag; a deployed one a smoke recipe too |
| `changelog` | a changelog rule, and with `--base` an entry for a user-visible change |
| `diagram` | the dev-flow model exists, is current and passes `atlas check` (unknown without the binary) |
| `ci` | the workflows exist and the required checks are jobs of the landing tier |
| `no-vendored` | no copied check script, and no script or config whose header comment says it is a copy |
| `wiring` | the hook and the CI job that run the check exist, can fail (no `--warn`, no `SKIP`) and pin the `tool` version of `dev-flow.toml` |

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
