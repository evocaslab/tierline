# Setup and rules

Hooks, the rules of `check` and the CI workflow. Overview: [README](../../README.md).

## As a hook

As a prek hook, built from the pinned release tag (the repository ships `.pre-commit-hooks.yaml`, hook `id: tierline`):

```yaml
repos:
  - repo: https://github.com/evocaslab/tierline
    rev: v0.6.0
    hooks:
      - id: tierline
```

Upstream `pre-commit` cannot build that hook: it runs `cargo install --path .`, which a virtual workspace refuses.
With `pre-commit`, use the `local` form, with the version pinned:

```yaml
repos:
  - repo: local
    hooks:
      - id: dev-flow
        name: dev-flow
        language: python
        entry: tierline check
        additional_dependencies: ["evocaslab-tierline==0.6.0"]
        pass_filenames: false
```

## Without the house rules

`tierline init --profile standard` writes a smaller setup: a short `AGENTS.md`, `dev-flow.toml`, the hook, the
`justfile` and the workflow, with no `docs/dev-flow.md` and no model. The default, `evocaslab`, writes the full set.
A repository can also turn rules off itself, in `dev-flow.toml` (`--skip` adds to the list):

```toml
[check]
skip = ["agents", "diagram"]
```

A skipped rule does not fail the check and is still shown with its answer: a `skipped (...)` line, or a `suppression`
object in `--json` and `--format ommascore`. With every rule that applies skipped, `check` exits 1.

## Rules of check and the CI workflow

| Rule of `check` | What it asks |
| --- | --- |
| `agents` | `AGENTS.md` and `dev-flow.toml` name the repo kind and link the flow |
| `tiers` | each tier names a recipe, hook or workflow that exists; no e2e run (`e2e`, `playwright test`, a `playwright-hook.sh`-style script) is in the landing tier unless the hook selects its files |
| `release` | a shipping repo has its release recipe and tag; a deployed one a smoke recipe too |
| `changelog` | a changelog rule, and with `--base` an entry for a user-visible change |
| `diagram` | the dev-flow model exists, is current (by commit dates, commits that only move pins or leave the workflow structure alone aside, or by the hook of `[diagram] current-by`) and passes `atlas check` (unknown without the binary) |
| `ci` | the workflows exist and the required checks are jobs of the landing tier |
| `no-vendored` | no copied check script, and no script or config whose header comment says it is a copy |
| `wiring` | the hook that runs the check exists, can fail (no `--warn`) and pins the `tool` version of `dev-flow.toml`, and a CI job runs it (no `SKIP`), or a CI job or a landing recipe calls `tierline run --tier landing` |
| `pins-fresh` | with `--latest X.Y.Z` only: no pin of this tool (`tool`, the hook config, the workflows) is behind it; a failure says `behind: major`, `minor` or `patch` |

The method behind the rules, what each command enforces, and the formats of the files `proof` and `stats` read:
[the development flow](../methodology/dev-flow.md) and [the gate tiers](../methodology/gate-tiers.md).

Everything works offline. `--required-file` takes the JSON of GitHub's "rules for a branch", fetched by the caller.
`TIERLINE_ATLAS_BIN` names the atlas binary.

`tierline ci` writes a GitHub Actions workflow with two jobs: `landing` runs the `T2` command of `[tiers]` on a push
to `main`, a pull request and by hand; `nightly` runs the command of the scheduled `[periodic.<name>]` tier (daily,
weekly or monthly; `merge` is not a clock) on its schedule and by hand, then pushes the tier records
(`refs/notes/tierline`). Only that job has `contents: write`. A tier that is absent or `"none"` gives no job. The tools
of the commands are the repository's own composite action `.github/actions/tierline-setup/action.yml` (input `tier`),
called when the file exists. A command with `${{` or a line break is refused, and so is a second scheduled tier.
