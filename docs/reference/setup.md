# Setup and rules

Hooks, the rules of `check` and the CI workflow. Overview: [README](../../README.md).

## As a hook

As a prek hook, built from the pinned release tag (the repository ships `.pre-commit-hooks.yaml`, hook `id: tierline`):

```yaml
repos:
  - repo: https://github.com/evocaslab/tierline
    rev: v0.7.0
    hooks:
      - id: tierline
```

That hook runs the check, but the `wiring` rule does not count it: `wiring` reads only your
`.pre-commit-config.yaml` and looks for `entry: tierline check` with the version in `additional_dependencies`. To pass
`wiring`, use the `local` form below, with `prek` too.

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
        additional_dependencies: ["evocaslab-tierline==0.7.0"]
        pass_filenames: false
```

## Without the house rules

`tierline init --profile standard` writes a smaller setup: a short `AGENTS.md`, `dev-flow.toml`, the hook, the
`justfile` and the workflow, with no `docs/dev-flow.md` and no model. The default, `evocaslab`, writes the full set.
A repository can also skip rules itself, in `dev-flow.toml` (`--skip RULE=REASON` adds to the list):

```toml
[check]
skip = [
  { rule = "agents", reason = "no house flow page here", added = "2026-12-24" },
  { rule = "diagram", reason = "the model is being drawn" },
]
```

Every skip needs a reason: one without it does not apply and fails as `skip-no-reason`. A skip of a rule that ran in
full and passed fails as `skip-unused`. A skipped rule does not fail the check and is still shown with its answer and
the reason: a `skipped (...)` line, or a `suppression` object in `--json` and `--format ommascore` (`added` is
optional, and OmmaScore honours a suppression only with it). The last line on stderr counts the failed, skipped, not
run and unknown answers. With every rule that applies skipped, `check` exits 1.

An unknown answer alone exits 0. With `--strict` it exits 2, unless a rule fails (1) or the unknown rule is skipped
with a reason (0).

## The original of a replaced script

`no-vendored` goes by path, so it also stops the repository that a replaced script comes from. That repository names
the file, and only that file is no longer called a copy:

```toml
[check]
originals = ["scripts/setup/setup-just.sh"]
```

An entry whose file is gone fails, and so does a named file whose header says it is a copy. `dev-flow.toml` is refused
when an entry is not a path the rule looks for.

## Rules of check and the CI workflow

| Rule of `check` | What it finds |
| --- | --- |
| `agents` | `AGENTS.md` or `dev-flow.toml` does not name the repo kind, or `AGENTS.md` does not link the flow |
| `tiers` | a tier names no recipe, hook or workflow that exists, a gate recipe does nothing, an e2e run (`e2e`, `playwright test`, a `playwright-hook.sh`-style script) is in the landing tier without selecting its files, or an enforced zone has no periodic run behind it |
| `release` | a shipping repo has no recipe that tags a version, or one that tags with no check before it; a deployed one has no release or smoke recipe or no `deploy-*` tag |
| `changelog` | `AGENTS.md` has no changelog rule, or with `--base` a user-visible change has no entry |
| `diagram` | the Atlas model of the flow is missing, is not current (by commit dates, commits that only move pins or leave the workflow structure alone aside, or by the hook of `[diagram] current-by`) or fails `atlas check` (unknown without the binary) |
| `ci` | the workflows folder of a shipping repo is empty, or a required check is no job of a landing-tier workflow |
| `no-vendored` | a copy of a script that this tool or another released tool replaces (the check scripts, `setup-just.sh`), or a script or config whose header says it is a copy |
| `wiring` | no hook that can fail (no `--warn`) runs `tierline check` at the `tool` version of `dev-flow.toml`, or no CI job (no `SKIP`) runs that hook and no CI job or landing recipe calls `tierline run --tier landing` |
| `pins-fresh` | with `--latest X.Y.Z` only: a pin of this tool (`tool`, the hook config, the workflows) is behind it; the finding says `behind: major`, `minor` or `patch` |
| `skip-no-reason` | a `--skip` or `[check] skip` entry gives no reason; it does not apply |
| `skip-unused` | a skip with a reason names a rule that ran in full and passed |

`tierline rules` lists them with on or off, `tierline explain ID` prints one entry: why, a bad and a good
example, the fix, weight, basis and the config keys. A record's `check` is `dev-flow-<rule>`.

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
