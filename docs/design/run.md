# tierline run: from planner to the runner of a tier's gate

Status: proposal, 2026-12-18. Claims are marked **measured** (run or counted here), **strong** (read in source or
official docs), **moderate** (docs or one source, not run here) or **weak** (inference). Builds on
[next-features.md](next-features.md) (select, shard, record), which is built but not yet released.

## Question

Today tierline checks the flow and plans the gate (`select`, `shard`, `record`, `time`), and "runs none of them". Each
repo glues the plan to the hooks itself. Should tierline also run the plan: select the hooks, order them fail-first,
split them into shards, stop at the first red, keep within the tier's limit and write the record? And should it go
further and own the checks themselves?

## Answer

**tierline decides and runs a tier's gate; the checks stay prek hooks and repo tools.** A new `tierline run --tier T`
executes the plan that `select`, the zones, the order and `shard` already compute, and writes the `tier-record/1`
line with per-hook results. It defines no check, hashes no input and caches no output. The caller (a CI job, a
just recipe, a fleet supervisor) keeps machines, queues, landing and metrics stores, and reads one result file.

The main trade-off: tierline grows from a checker into a process runner, so it owns process groups, parallel shards,
output and exit codes on every platform. In return about 23 copies of a hand-written gate script (11 variants) and one
large repo-specific runner shrink to one recipe line, and every repo gets fail-first, fail-fast, zones and records
that today only the largest one has.

## What exists (the plan is half built)

| Piece | Where today | What it does |
| --- | --- | --- |
| `select` | tierline (unreleased) | hooks a diff needs, `full-on`, `unknown` runs |
| zones, periodic tiers | tierline item `select-zones-and-periodic-tiers` | skip a zoned hook when every path is safe; shadow mode |
| `shard` | tierline (unreleased) | LPT split by measured seconds within a budget |
| `record` | tierline (unreleased) | pass/fail per tree as git notes, `deferred` |
| `time` | tierline 0.3.x | limits, load-fair seconds, waits, process-group stop, `--result` |
| per-hook results, fail-first order, flakes | tierline items `record-hook-results`, `select-order-fail-first`, `flaky-from-records` | read and rank by records |
| the run itself | each repo's `scripts/quality/gate.sh` | fixers, checks, stop at first red, pass record by tree |

Counted on the managed clones (**measured**, 2026-12-18): 55 clones have a `.pre-commit-config.yaml`; 23 carry a
`scripts/quality/gate.sh`, in 11 different variants. The common one (180 lines) runs fixers then checks, stops at the
first failing stage and writes its own pass record by tree in the git dir: a private copy of what `record` does. The
largest repo's runner adds a fast path by area, a selection by input maps and nightly freshness, a shadow mode and
metrics (about 800 lines across its `gate.sh`, `gate_select.py` and `gate_scope.py`; its background runner, queue
and metrics store stay with it). tierline's own `no-vendored` rule
already counts such copies as a smell.

What the red runs cost (**measured** from one fleet's ship log, 2026-12-04 to 2026-12-18): red gates took 90 h against
141 h green in the busiest repo and 26 h against 24 h in the slowest client repo, and the red time sits in a few slow
hooks run after cheap ones (one e2e hook alone 12.8 h). Order and stop-at-first-red are run-time decisions: a planner
can print them, but only the runner can keep them.

## Options

### A. Stay a planner

tierline prints JSON; each repo runs it. Cheapest to keep, no process code beyond `time`. But the plan is not the
behaviour: each runner must read `command`, order it, run shards, stop on red, collect per-hook seconds and write the
record. That is the 23 copies again, and the per-hook results that fail-first and flakes need never get written in a
form tierline reads. Fail-first stays a JSON field nobody honours.

### B. `tierline run` over prek hooks (recommended)

`run` = plan + execute. It calls the hook runner the config names (prek, or pre-commit one id per call) once per
selected hook, in the planned order, shards side by side, stops on the first red (or `--keep-going`), stops a run past
twice the tier limit (the `time` code), and writes the record with each hook's result and seconds. `--dry-run` prints
the plan and runs nothing, so the planner stays usable on its own. Checks stay where they are: hooks in
`.pre-commit-config.yaml`, recipes in the justfile.

Cost: one prek start per hook (**measured**: 0.06 s for a hook with nothing to do with prek 0.6.1, so about 9 s for
150 hooks; acceptable, and grouping a shard's cheap hooks into one call is a later option). prek's own
equal-priority concurrency is not used inside a call; shards replace it.

### C. tierline defines the checks (replace prek or just)

Tasks with declared inputs and outputs, hashing and a cache, as moon, Nx, Turborepo, Bazel, Pants and mise do. Most
exact (a cached pass per task, not per tree), and it would allow a cache across machines. But every repo must declare
each check's inputs, which is the adoption cost those tools pay through plugins and project graphs; prek and the hook
ecosystem would be rewritten; and the 55 repos would migrate their configs. Rejected for now; the per-hook input hash
(next-features option C) can come later inside B without owning the definitions.

### D. A runner in each consumer (the HQ way, generalized by templates)

Ship a better `gate.sh` template instead. Rejected: templates drift (11 variants already), and the template cannot read
tierline's records or zones without growing into option B in shell.

## How the others split "decide" from "run" (primary sources, read 2026-12-18)

- **moon**: tasks are commands run as child processes; `moon ci` runs the tasks affected by changed files and is
  `moon exec` with `--affected`, `--on-failure=continue`, and writes a JSON run report (**strong**). Owns the task
  definitions.
- **Nx**: hashes a task's inputs (sources, runtime values, arguments), replays terminal output and outputs from a local
  or remote cache on a hit (**strong**). Owns definitions and cache.
- **Turborepo**: a global hash and a task hash; caches only declared `outputs` and replays logs; runs the
  `package.json` scripts (**strong** for hashing, **moderate** for the wrapping). Wraps existing scripts, owns the graph.
- **Bazel**: `--keep_going` builds what it can past an error; test results are cached and rerun only when inputs change
  or a test failed; `--flaky_test_attempts` reports a test that fails then passes as FLAKY (**strong**). Owns
  everything.
- **Pants**: `--changed-since` with `--changed-dependents=direct|transitive` selects targets for `lint` and `test`;
  linters are Pants plugins (**strong**). Owns the checks.
- **lefthook**: a hook runner like prek: `parallel`, `piped` (stop after the first failure; refused together with
  `parallel`) and `priority` (**strong**). Runs hooks, no records or tiers.
- **mise**: a task runner with `depends`, `sources`/`outputs` to skip up-to-date tasks, parallel jobs (**strong**).
- **Dagger**: pipelines as code in containers, functions cached by default, "checks" that can be required in a merge
  queue (**moderate**). Owns the run environment.
- **prek**: selects by id, `--skip`/`SKIP`, `--fail-fast`, `--from-ref`/`--to-ref`, `--dry-run`; no JSON output for
  `run` (**strong**). Per-hook results therefore come from one call per hook, not from parsing its output.

Lesson: every tool that owns the definitions also asks each repo to declare inputs (C). The tools that wrap existing
commands (Turborepo over scripts, moon over commands, lefthook over hooks) own ordering, stopping and reporting, which
is option B's scope. None of them knows tiers, budgets or a pass carried by tree across machines; that is tierline's
own part.

## Picture

```mermaid
flowchart LR
    accTitle: tierline run
    accDescr: The caller starts tierline run for a tier; tierline plans from the hook config, dev-flow.toml and the records, runs prek hooks in shards and writes the record and a result file.
    caller(["Caller: recipe, CI job, supervisor"]) -->|"run --tier landing"| plan
    subgraph tierline["tierline (decides and runs)"]
        plan["plan: select, zones, fail-first, shard, budget"] --> exec["execute: shards side by side, stop on red, limits"]
        exec --> rec["record: tier-record/1 with per-hook results"]
    end
    cfg[(".pre-commit-config.yaml, dev-flow.toml")] --> plan
    notes[("refs/notes/tierline")] -->|"past results, pass by tree"| plan
    exec -->|"one call per hook"| hooks["prek hooks and repo tools (the checks)"]
    rec --> notes
    rec -->|"--result FILE"| caller
    caller -.->|"keeps"| own["machines, queue, landing, metrics, push of notes"]
    classDef person fill:#F2E6ED,stroke:#A8558A,stroke-width:2px,color:#1B1F24
    classDef service fill:#D9EAF3,stroke:#0072B2,stroke-width:2px,color:#1B1F24
    classDef store fill:#E0ECE0,stroke:#2E7D32,stroke-width:2px,color:#1B1F24
    classDef external fill:#E9E9E9,stroke:#6E6E6E,stroke-width:2px,color:#1B1F24,stroke-dasharray:5 3
    class caller person
    class plan,exec,rec service
    class cfg,notes store
    class hooks,own external
```

Tiers with `run` (T0 is unchanged: prek runs the staged files on commit):

| Tier | Call | Selection | Stop |
| --- | --- | --- | --- |
| T1 push | `tierline run --tier push` | selective, zones enforced or shadow | first red |
| T2 landing | `tierline run --tier landing --base origin/main` | selective, skipped ids `deferred` | first red, fail-first order |
| T3/T4 periodic | `tierline run --tier nightly --full` | every hook, shards by budget | `--keep-going`, every failure listed |
| release | `tierline record check <tag> --tier release` or `run --full` | none | a full pass of the tree is required |

## The design of `run`

- `tierline run [DIR] --tier T [--base REF] [--full] [--shards N | --budget S] [--keep-going] [--dry-run]
  [--result FILE] [--hooks-log FILE]`. Exit 0 pass, 1 a hook failed, 2 usage, 3 stopped at twice the limit.
- Plan = `select` (with zones and `mode`) + `--order fail-first` from the records + `shard` with times from the
  records. `--dry-run` prints it as JSON and runs nothing.
- Pass reuse: when `record check` proves a full pass of this tree for the tier, `run` prints `carried` and exits 0
  without running (Bazel's cached test result, at tree granularity). `--no-carry` turns it off.
- Each hook runs as its own process group with the `time` code (limits, load-fair, waits); output goes to the terminal
  with a prefix per shard and to one log per hook. A hook's seconds and result go into the record (`hooks` list of
  `record-hook-results`).
- Fixers: `run` passes no fixer mode. A gate whose hooks rewrite files fails on the rewrite (prek's own rule), so a
  repo runs its fixers before `run` (its `q-fix`), not inside the gate.
- Shards in one checkout share files and build folders. A hook config may name a `lock` group in `dev-flow.toml`
  (`[run.locks] cargo = ["clippy", "cargo-test"]`); hooks of one group go to one shard.
  A call also holds a file lock of each of its groups under the git common dir, so runs in other worktrees wait.
- No network, no new dependency: notes are pushed by the caller, as today. The `wiring` rule learns that a landing
  recipe calling `tierline run --tier landing` is a wired gate.
- Not in scope: defining checks, input hashing per hook, a cache of outputs, remote execution, retries (flakes are
  reported from records first; an automatic retry is a later, separate choice with its own Gate-change).

## Phases

1. **Release what is built.** `select`, `shard` and `record` ship (0.4.0), with the zone and periodic keys accepted
   (item `select-zones-and-periodic-tiers`). Done when: a release tag exists and a consumer can pin it.
2. **Per-hook results in records** (item `record-hook-results`). Done when: `record add --hooks` writes them and
   `shard --times-from-records` reads them, tested.
3. **`run` MVP, sequential.** Plan, one call per hook, stop on red, limits, record with hooks, `--dry-run`,
   `--result`. Done when: tierline's own `q-check` gate runs through `tierline run --tier landing` and its vendored
   `gate.sh` stage list is gone, and a fixture repo test covers pass, red stop, limit stop and `carried`.
4. **Order and shards in `run`.** Fail-first (item `select-order-fail-first`) and parallel shards with lock groups.
   Done when: a fixture with a cheap failing hook stops within its seconds, and a three-shard fixture runs side by side
   within its predicted makespan plus 10 %.
5. **Adoption.** The gate-script template becomes one `tierline run` line; repos move in order of red gate hours.
   Done when: the two slowest repos land through `run` for a week, and red gate hours drop (target half, measured from
   the ship log against the 2026-12-04 to 2026-12-18 baseline).
6. **Flakes from records** (item `flaky-from-records`), then decide on a retry. Done when: `tierline flaky` lists hooks
   that failed and then passed on one tree, from a fixture.

## Risks

- **Scope creep** into a build system (C). Guard: the not-in-scope list above; a check is never defined in tierline.
- **Process handling on Windows** (no process groups, no process table for waits). `run` keeps what `time` does there
  today and says so; parallel shards may be Unix only at first (**weak**).
- **Per-call start cost** for very many tiny hooks (**measured** 0.06 s each); grouping cheap hooks of one shard into
  one prek call costs the per-hook seconds of those hooks.
- **Two places to set an order**: prek's `priority` and tierline's fail-first. `run` ignores `priority` across calls
  and says so in the README.
- **Trust in carried passes**: records are not signed (next-features); a carried pass is as good as the notes ref.

## Sources (read 2026-12-18)

- moon tasks: https://moonrepo.dev/docs/concepts/task ; `moon ci`: https://moonrepo.dev/docs/commands/ci
- Nx caching: https://nx.dev/docs/concepts/how-caching-works
- Turborepo caching: https://turborepo.dev/docs/crafting-your-repository/caching
- Bazel user manual (`--keep_going`, `--cache_test_results`, `--flaky_test_attempts`): https://bazel.build/docs/user-manual
- Pants target selection: https://www.pantsbuild.org/dev/docs/using-pants/advanced-target-selection ;
  https://www.pantsbuild.org/dev/reference/subsystems/changed
- lefthook `piped` and `priority`: https://lefthook.dev/configuration/piped/ ; https://lefthook.dev/configuration/priority/
- mise task configuration: https://mise.jdx.dev/tasks/task-configuration.html
- Dagger: https://docs.dagger.io/ ; cache policy: https://dagger.io/blog/cache-control-for-modules/
- prek CLI: https://prek.j178.dev/reference/cli/
