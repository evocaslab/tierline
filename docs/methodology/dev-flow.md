# The development flow tierline checks

One flow for a small team: short branches off a trunk that is always releasable, checks in tiers, one build promoted by
tag. This page is the method; [gate-tiers.md](gate-tiers.md) says what belongs in each tier. The last column of every
table here names what the tool enforces; "not enforced" means it is on you.

```text
item -> short branch -> T0 commit -> T1 push -> T2 landing gate -> main (always releasable)
main -> T3 after merge (full end-to-end) -> one build, stamped -> release gate on that build -> tag -> deploy
T4 periodic on main -> files work items; a red one blocks a release, not a landing
```

## Rules

| Rule | Why | Enforced by |
| --- | --- | --- |
| Work on a branch, merge to the trunk within a day or two | small batches conflict less and are easier to review | not enforced |
| Gate the branch merged with the trunk, not the branch alone | two green branches can be red together | not enforced |
| The trunk is always releasable; unfinished work sits behind a flag | a release never waits for a clean-up | not enforced |
| Build once; promote the same build; roll back by deploying the previous tag | what was tested is what runs | `check` asks a deployed repository for `deploy-*` tags and release and smoke recipes |
| A failed check is fixed at its cause, never skipped | a skipped check stops meaning anything | `check` (`wiring`) refuses a hook or CI job that runs the check with `--warn` or `SKIP` |
| Every tier exists or says "none" | a tier that is silently missing protects nothing | `check` (`tiers`) |
| The flow is followed, not only declared | configuration that is not installed does nothing | `proof` |

A separate staging environment is worth its upkeep only when the production-like run cannot be had otherwise: data
migrations that cannot be rehearsed on a copy, integrations with no test mode, or users who must accept a change before
it goes live. Not enforced.

## Time budgets

| Tier | Default limit | Change it with |
| --- | --- | --- |
| commit (T0) | 15 s | `[budgets] commit` (only tighter) or `[[override]]` |
| landing (T2) | 180 s | `[budgets] landing` or `[[override]]` |
| release | 1800 s | `[budgets] release` or `[[override]]` |
| nightly (T4) | 7200 s | `[budgets] nightly` or `[[override]]` |

`budget` prints the limit that applies. `time --tier TIER -- CMD` runs a command, warns over the limit and stops it,
with everything it started, past twice the limit (exit 124). `proof` (`time`) judges recorded commit and landing runs of
the last 7 days: the median must be within the limit and the 90th percentile within twice the limit. `time` does not
record runs itself; the caller's wrapper does.

## `dev-flow.toml`

At the repository root. A file that is wrong is refused with one line; the built-in values are never used instead.

```toml
kind = "web-app"          # desktop-app, library, tool, bot, client-app, static-site, web-app or notes
tool = "0.3.0"            # the pinned tierline version of the hook and the CI job

[tiers]                   # T0 to T4: one line of text each, for people
T0 = "git commit"
T2 = "just q-check"

[budgets]                 # seconds; only tighter than the defaults
commit = 10

[[override]]              # a looser limit needs a reason
tier = "landing"
limit = 300
reason = "the integration tests need a database container"

[diagram]                 # optional
current-by = "model-current" # a hook that fails when the model is out of date
```

`check` (`diagram`) asks the model to be no older than the hooks and workflows, by commit dates. A commit that only
moves pins does not count: an action's SHA or version tag with its version comment (`uses:`), a hook `rev`, and the
versions in `additional_dependencies`. Nor does a workflow edit that leaves its structure alone (names, comments,
`with:` options, cache steps, `retention-days`); triggers, jobs, `needs:`, `if:`, `continue-on-error:`, actions and
`run:` commands are the structure. A staged change of that kind without a staged model fails before the commit,
not only after it. A change of the model that is staged counts as newer than every commit, so the
commit that changes the flow can carry it. A repo whose hooks
change often and whose model is generated or compared by its own hook names that hook in `current-by`: the hook must
exist in a commit or landing stage, and the dates are then not compared.

The keys `prepare`, `offline` and `[placement.<action>]` are optional. `check` only checks their shape; the commands
`prepare`, `offline` and `placement` print them for the scripts that run the flow.
The optional key `load-fair = true` (default `false`) makes `tierline time` count a wall second of a machine whose load
is above its CPU count as `(cpus / load)^2` seconds, never less than 0.25, so that other work on the machine does not
fail a run; a stuck run is still stopped at 8 times the limit in wall time.
The optional table `[select]` takes `full-on` (regular expressions of paths whose change makes `tierline select`
ask for every hook, added to the built-in ones: hook configs, `dev-flow.toml`, `.gitmodules`, lockfiles), `mode`,
`unmapped` and `[select.zones.<name>]`; zones only report until `mode = "enforce"`. `[periodic.<name>]` declares a
tier that runs on a clock. The keys are in the README.
`check` (`agents`) asks for a repo kind (`--kind`, else this file, else a `dev-flow: <kind>` line in `AGENTS.md`) and
asks `AGENTS.md` to link the flow.

`tierline init` writes a first version of all of this into a repository that has none of it.

## Proving the flow

`tierline proof` answers six questions from the checkout and the records you pass, and a seventh, `deferred`, in a
repository with tier records. Each is `ok`, `fail` or `unknown`, and `unknown` is not a pass.

| Condition | `ok` means |
| --- | --- |
| `t0` | commit-stage hooks are configured; the installed pre-commit hook is executable and runs `hook-impl` |
| `t2` | `just q-check` exists |
| `t4` | every daily workflow named "nightly", or the `nightly` job of the `tierline.yml` that `tierline ci` writes, has a green run, scheduled or started by hand, no older than 36 hours (`--nightly-runs`) |
| `release` | `just release` (or `release-cut`) runs the gate before anything else, or there is no such recipe and no release tag |
| `model` | `AGENTS.md` links a `dev-flow.md` page of the repository that exists, and `docs/architecture/dev-flow/atlas.yaml` exists |
| `time` | commit and landing each have 5 or more runs in 7 days, within budget, and no row is unreadable (`--runs` or `--records`) |
| `deferred` | every commit of the default branch since the last green full run is at most 36 hours old (`--records`) |
| `periodic` | only with a blocking `[periodic.<name>]`: a pass within `max-age`, the newest record not red (`--records`) |

The readings of scripts are narrow on purpose; what they cannot follow is not `ok`.

- `t0`: the folder is the top of its clone. The hook is the shim of `prek` (its last command is `hook-impl`) or the
  template of `pre-commit`, with no `exit 0` in it.
- `release`: the gate is `just q-check`, `just q-gate-cached`, `just q-passed` or `gate*.sh passed`. It is the first
  dependency of the `release` (or `release-cut`) recipe, or its first command, or the first command of the script the recipe runs first.
  Only comments, `set`, plain variable assignments and `cd` may stand before it. In a script, `set -e` must be on
  before the call. The call may end in `|| exit` with a status from 1 to 255 or `$?`, and nothing else.
- `release` without a recipe: a shallow clone, or one set not to fetch tags, is `unknown`.
- `model`: a link to a page outside the repository is `unknown`.
- `t4`: only runs with `event` equal to `schedule` or `workflow_dispatch` count; a record without `event` is `unknown`.

The tool reads no network. Save the nightly's runs first and pass the file:

```bash
gh run list --workflow nightly --status completed --json conclusion,createdAt,event,workflowName > nightly.json
```

`--runs` takes JSON lines, one per timed run: `ts` (ISO 8601), `tier` (`commit` or `landing`), `run_s` (seconds) and
optionally `repo`; a row that names another repository is not counted. A broken line, a row without `tier`, and a row
of the tier without a readable past `ts` or a `run_s` of 0 or more make `time` `unknown`.

`record add` writes a tier record as a git note (`refs/notes/tierline`), and `record check` and `proof --records`
read them; fetching and pushing the ref is the caller's. A record proves a pass of its tree only. A failure cancels the
passes of that tree that are not later, after it only a full pass counts, and whatever cannot be read proves nothing.
For `deferred`, a green full run is a pass of `landing`, `nightly` or `release` with no deferred hook. A record that a
selective run wrote without its deferred hooks claims a full run: the records are as true as whoever writes them, and
they are not signed.

## Measuring speed

`tierline stats` counts release (`v*`) and deploy (`deploy-*`) tags per week. With `--log` it also reads a ship log:
JSON lines, one per attempt to land a branch.

| Field | Meaning |
| --- | --- |
| `ts` | required; the attempt's end, ISO 8601 |
| `repo` | required; the repository's name |
| `branch` | the branch; attempts of one branch are one piece of work until it ships, then the name starts anew |
| `shipped` | `true` when this attempt landed it |
| `total_s` | seconds of the attempt |
| `lander_s` | seconds it waited for the landing lane |
| `gate_s` | seconds of the gate run |
| `failed_stage` | where it stopped; `merge`, `land` and `held` count as congestion, the rest as the branch's own |
| `gated_twice` | `true` when one attempt ran the gate twice |
| `tree` | the git tree that landed, to find the branch's last commit |

It reports attempts, failures, median and 90th percentile minutes to land, lane minutes, waiting, and the minutes from
the last commit to the landing. The history of other repositories is not read, so those last columns are `n/a` for them.
A number that needs a field which one attempt of the repository lacks (or gives as negative) is `n/a` (`null` in JSON),
never 0.
These are local measures of delivery speed, not the DORA metrics, though they answer related questions.

## Sources

The flow and its limits are a house method built on published practice; the numbers in the tables are defaults chosen
for a small team, not research results. Pages read 2026-12-06:

- DORA: [trunk-based development](https://dora.dev/capabilities/trunk-based-development/),
  [working in small batches](https://dora.dev/capabilities/working-in-small-batches/),
  [continuous delivery](https://dora.dev/capabilities/continuous-delivery/),
  [software delivery metrics](https://dora.dev/guides/dora-metrics/).
- [Trunk Based Development](https://trunkbaseddevelopment.com/): short-lived branches and feature flags.
- Martin Fowler: [Deployment Pipeline](https://martinfowler.com/bliki/DeploymentPipeline.html),
  [Feature Toggles](https://martinfowler.com/articles/feature-toggles.html).
- [Canarying releases](https://sre.google/workbook/canarying-releases/), Google SRE Workbook.
- [Dev/prod parity](https://12factor.net/dev-prod-parity), The Twelve-Factor App.
