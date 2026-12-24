# Architecture

Reviewed against the code on 2026-12-19.

`tierline` is a command-line program. A developer or a CI job runs it in a repository to check the development flow:
the tiers, their time budgets and the gate wiring. It works offline; `check`, `budget`, `backlog-files`, `proof` and
`stats` and `shadow` write nothing to the repository, `record` writes only git notes, `init` adds the files of a new setup and changes none, `ci` writes one workflow file, `time` runs the
command it is given, and `run` runs the repository's hooks through `prek` or `pre-commit` and records the result. When asked, `time` also reads the caller's log files and queue folders to leave waits out of the
counted seconds, and writes a result file. `landed` and `branches` are the two commands that reach a network: `git`
asks `origin` for its default branch and fetches from it, and `branches --delete` deletes merged branches there and in the clone.

## Context

```mermaid
flowchart LR
    accTitle: Context
    accDescr: A developer, a git hook or a CI job runs tierline, which reads the repository, runs git and just, and for run the hook runner.
    caller(["Developer, hook or CI job"]) -->|"runs [CLI]"| tool["tierline [Rust]"]
    tool -->|"reads [files]"| repo[("Repository [directory]")]
    tool -->|"calls [subprocess]"| local["git, just [external]"]
    tool -->|"run: one call per hook [subprocess]"| runner["prek or pre-commit [external]"]
    tool -->|"reads and writes records [git notes]"| notes[("Tier records [refs/notes/tierline]")]
    tool -->|"landed, branches: fetch and delete [git]"| origin["origin remote [external]"]
    classDef person fill:#F2E6ED,stroke:#A8558A,stroke-width:2px,color:#1B1F24
    classDef service fill:#D9EAF3,stroke:#0072B2,stroke-width:2px,color:#1B1F24
    classDef store fill:#E0ECE0,stroke:#2E7D32,stroke-width:2px,color:#1B1F24
    classDef external fill:#E9E9E9,stroke:#6E6E6E,stroke-width:2px,color:#1B1F24,stroke-dasharray:5 3
    class caller person
    class tool service
    class repo,notes store
    class local,runner,origin external
```

## Containers

One process: the `tierline` binary. No service or database. The only state it keeps is the tier records: JSON lines in
the git notes of `refs/notes/tierline`, written by `record add`, `record merge` and `run` with local `git` calls. The caller
fetches and pushes the ref.

## Codemap

- `crates/tierline-core/`: the rules over a `Checkout` trait; no IO, no process calls.
  - `check/`: one module per rule of `tierline check`; `check/repo.rs` loads what the rules share; `check/landed.rs`
    and `check/branches.rs` judge what `landed` and `branches` print and delete; `check/proof.rs`
    holds the conditions of `tierline proof`, `check/script.rs` what can be shown from a script or a hook.
  - `ci.rs` turns the text of `dev-flow.toml` into the text of the GitHub Actions workflow.
  - `text.rs` writes out control characters of text that came from a repository or a log.
  - `flow.rs` reads and validates `dev-flow.toml`; `budget.rs` gives the time limits and the weight of a loaded second;
    `select.rs` names the hooks a diff needs, `run.rs` turns that into one call per hook, `shard.rs` splits them by measured time and
    `order.rs` ranks them fail-first;
    `plan.rs` picks the `[[gate.scopes]]` of a diff (`flow/gate.rs` reads them);
    `record.rs` reads tier records and says what they prove about a tree; `shadow.rs` what they prove about zones that only report; `steps.rs` names the running steps from a process table and says when a queued run only waits; `backlog.rs` picks
    item files.
  - `stats.rs` turns tags, a ship log and git history into the speed report; `time.rs` reads dates and timestamps.
- `crates/tierline/`: the binary. `report.rs` (`proof`, `stats` and `shadow`: reads the installed hook, the record files and
  the clock), `commands.rs` (arguments), `branches.rs` (`landed` and `branches`: fetch, print, delete), `ledger.rs` (`record`: tier records as git notes), `select.rs`
  and `shard.rs` (the changed files and the hook config), `run.rs` (runs the plan, in shards side by side when asked, and records it), `tail.rs` (shows the log of a
  running hook), `init.rs` (writes a new setup from the templates in `init/`), `ci.rs` (writes the workflow, or with `--check` says it
  is not current), `checkout.rs` (reads the repository, runs `git`, `just`
  and the atlas binary), `limited.rs` (a timed run in a session of its own), `load.rs` (the machine's load and CPU count), `waits.rs` (the wait markers of logs and the queue tickets), `tree.rs` (the processes below a child, tool
  time limits), `output.rs`, `records.rs` (the findings as `check-result/1` records).
- `crates/tierline/tests/`: a fixture repository that passes every rule; each test breaks one thing.
- `crates/splitcheck/`: a program of its own (`splitcheck`, not released) that names what is big enough to split,
  dependency cycles and forbidden uses, and fails on a new or grown unit against the baseline of `splitcheck.toml`.
  `tree.rs` lists and reads the files and the history, `adapters/` has one adapter per language behind the `Language`
  trait (`rust.rs` adds Cargo packages, test binaries and crate dependencies, with `graph.rs` the module uses;
  `python.rs` and `web.rs` the imports, from tree-sitter syntax trees), `deps.rs` finds cycles (petgraph) and forbidden
  uses, `cochange.rs` reports files that
  change together, `config.rs` reads the limits and writes the baseline. It depends on no `tierline` crate and none
  depends on it.
- `docs/site/`: the static docs site, committed. `scripts/docs/site.py` writes its pages from `docs/site-src/`, the
  README and `docs/methodology/`, and renders the Atlas diagrams; a hook fails when they are stale. `data.js` holds
  recorded runs, written and compared by `tests/docs_site.rs`; `share.js`
  (share and heading links) and `search.js` (search over `search-index.js`, which `site.py` writes) are hand-written.
  `scripts/docs/a11y/` runs axe on every page.

## Invariants

- No network access, except what `git` does for `landed` and `branches`; no HTTP client is a dependency.
- `tierline-core` does not touch files or processes (its dependencies hold no IO crate).
