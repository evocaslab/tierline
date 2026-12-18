# Next features: selective gate, cost model, tier records

Status: proposal, 2026-12-17. Steps 1 to 4 of the build order are built (the README says how they behave where this
note leaves room); the rest is not. Claims are marked **strong** (read in source or official docs),
**moderate** (docs or one source, not run here) or **weak** (inference).

The problem: a repo with ~150 hooks, most of them `files:`-scoped and a few `always_run`, lands with
`--all-files`, and its landing gate's p95 is several times its target. Most of that time goes to hooks whose files the
change does not touch. The three features below cut that time. Each one keeps tierline offline and keeps `unknown`
meaning "run it".

## 1. Selective gate: `tierline select`

**What it does.** It reads `.pre-commit-config.yaml` and the changes between `merge-base(BASE, HEAD)` and `HEAD`, then
names the hooks this diff needs. tierline does not run the hooks. The caller runs the named hooks with
`--all-files`: the selection picks *which hooks* run, not *which files* they see. A checker that runs on the whole tree
(types, tests) still sees the files that import a changed one.

**How prek and pre-commit run (verified).**

- pre-commit `--from-ref/--to-ref` diffs `old...new` with `git diff --name-only` (no `--diff-filter`). The
  `Classifier` then drops every path where `os.path.lexists` is false, so a deleted path never reaches a hook
  (**strong**, source of `git.py` and `commands/run.py`). `--name-only` with rename detection prints only the new name.
  The claim "prek and pre-commit skip a `files:`-scoped hook whose matching file was only deleted or renamed away" is
  **true** for pre-commit.
- prek's changed-files diff uses `--diff-filter=ACMRT`, which drops `D` (**moderate**: prek 0.3.9 source on docs.rs;
  not re-checked on the current release). The same skip holds there.
- A hook with no matching file is skipped unless `always_run`. `pass_filenames: false` only drops the arguments; it
  does not widen the match (**strong**, `run.py`).
- Selecting hooks: pre-commit takes **one** hook id (`pre-commit run <id>`). prek takes several positional
  selectors (`prek run id1 id2`) and a `--skip` (**strong**, prek CLI reference).

**The rule tierline adds.** It reads `git diff -z --name-status -M BASE...HEAD`. A deleted path, and **both** the
old and the new path of a rename, count as touched. A deletion can break whatever the hook checks across the tree, so
tierline is deliberately wider than prek here.

**Selected when any of these holds (otherwise the hook is skipped):**

1. `always_run: true`; or the hook has no `files` (it means all files) and the diff touches any path.
2. A touched path passes the top-level `files`/`exclude` and the hook's `files`/`exclude`. Both are Python
   `re.search` patterns.
3. `types`, `types_or` or `exclude_types` cannot be decided from the extension with a small built-in table. Tags
   such as `executable`, `text` on an unknown extension, or a shebang need the file's content, so the hook is
   selected.
4. A pattern does not compile in Rust's `regex` (lookaround, backreferences): the hook is selected and listed under
   `unknown`.
5. The diff touches the hook's own `entry` file, if `entry` names a path in the repo.
6. The stage filter keeps the hook in the gate's stage. It reads `stages` (old names mapped) and `default_stages`.

**Full run (every hook) when** any of these holds:

- a path in `[select] full-on` of `dev-flow.toml` changes (default: the hook config, `dev-flow.toml`, lockfiles);
- the merge-base is missing (shallow clone, unknown ref);
- the config cannot be parsed, uses nested configs (prek workspace mode) or has a `repo: meta` hook;
- a submodule changed.

Each case has a `reason` in the output.

**Passing the ids.** tierline does not use the `SKIP=` environment variable or prek's `--skip`. The wiring rule
already flags `SKIP` in the gate, and a deny-list goes stale. tierline prints a positive list instead: an argument
vector the caller runs as is. For prek that is `prek run --all-files <ids...>`. For pre-commit it is one call per id,
which costs a startup per hook; `command` is then a list of argument vectors. Duplicate ids select every hook with that
id, as prek does.

```json
{"schema_version":1,"base":"<sha>","head":"<sha>","mode":"selective","reason":null,
 "selected":[{"id":"ruff","why":"files: src/app.py"}],"unknown":[{"id":"x","why":"types: executable"}],
 "skipped":["mypy-docs","..."],"command":[["prek","run","--all-files","ruff","x"]]}
```

**Where the result is trusted.**

| Tier | Selective? | Note |
| --- | --- | --- |
| T0 commit | already is | prek runs on the staged files |
| T1 push | yes | advisory anyway |
| T2 landing | yes | the skipped ids go into the tier record as `deferred` |
| T4 nightly on main | no | always `--all-files`; red blocks a release and a deploy, not a landing |
| release | no | `release` needs a full PASS of the tagged tree (`deferred` empty) |

`proof` gets a condition, `deferred`: every main commit since the last green full run is either covered by that run
or listed as open, so a deferred failure shows up within one night.

**Options.**

- **A (recommended).** Path-based selection with conservative fallbacks; the selected hooks run with `--all-files`.
  Cost: a small selector in core, plus git calls in the binary.
- **B.** Run prek `--from-ref/--to-ref` and trust its file filtering. Rejected: it has the deletion gap, and a checker
  then sees only the changed files.
- **C.** Content hashes of each hook's inputs (the bazel-diff style). The most exact, but each hook would need its
  inputs declared. Later, if A selects too much.

**Risks.**

- A hook whose real inputs lie outside its `files` pattern: a code generator, or a test reading fixtures. The
  remedy is a `full-on` path or a widened `files`; the nightly catches what slips through (**moderate**).
- Python `re` differs from Rust `regex`. Compile failure falls back to "selected", but a pattern that compiles and
  means something else does not (**weak**; test every pattern of the fixture repos both ways in a test).

## 2. Cost model: `tierline shard`

**Input.** The caller supplies a JSON lines times file, one row per hook: `{"hook":"ruff","s":4.2,"cores":1}`. The
caller decides what `s` means (p50 or p90 from its own metrics). tierline reads no other database. A hook missing from
the file counts as the largest measured time and is listed under `unmeasured`. That is the safe guess: a new hook is
not assumed cheap.

**Algorithm.** LPT (longest processing time first): sort by seconds, descending; give each hook to the shard with the
least work so far. Its makespan is at most (4/3 − 1/(3m)) of the optimum (**strong**, scheduling literature), and it
costs a sort. The shard count is
either `--shards N` or the smallest N with makespan ≤ `--budget`, capped by `--cores` divided by the largest `cores`
of a hook. Inside a shard the hooks keep config order, so a generator still runs before its checker.

```json
{"schema_version":1,"budget_s":420,"cores":16,"makespan_s":388.0,"within_budget":true,
 "shards":[{"hooks":["clippy","ruff"],"predicted_s":388.0}],"unmeasured":["new-hook"]}
```

**Options.**

- **A (recommended).** LPT with a budget and a core cap.
- **B.** Fixed round-robin by config order: simple, but a few slow hooks bunch up in one shard.
- **C.** An exact bin-packing solver: better by at most a third over LPT, at the cost of a dependency and opaque
  output.

**Risks.**

- Shards in one worktree contend for build locks: two cargo hooks share `target/`. A later field `"lock":"cargo"`
  keeps such hooks in one shard (**moderate**).
- Fixer hooks that rewrite files race in parallel; in a check-only gate they fail instead of rewriting (**weak**).

## 3. Tier records as git notes: `tierline record`

**Format.** Records live in `refs/notes/tierline` (the ref can be changed), one JSON line per record. A reader skips
blank lines and lines it cannot read, so a blank line from `git notes append` does no harm.

```json
{"schema":"tier-record/1","commit":"<sha>","tree":"<sha>","tier":"landing","result":"pass","tool":"tierline 0.4.0",
 "ts":"2026-12-17T10:00:00Z","run_s":312.5,"machine":"<opaque id or absent>","deferred":["mypy-docs"],"ran":41}
```

`machine` is whatever the caller passes, absent by default. Notes pushed to a public remote are public, so no host
name goes there by default. `tree` lets a check accept a record of another commit with the same tree, which covers a
squash or a merge commit made after the gate passed.

**Merge.** `cat_sort_uniq`: it concatenates, sorts and drops duplicate lines (**strong**, git-notes docs). A line is a
whole record and records carry `ts`, so order does not matter, and the same record fetched twice collapses into one.
`union` also works, but it keeps duplicates. tierline passes `-s cat_sort_uniq` itself, so it does not rely on the
user's `notes.<name>.mergeStrategy`.

**Network: the caller runs git push and fetch; tierline runs local git subprocesses only.** tierline already runs
`git` as a subprocess (`checkout.rs`). Writing a note (`git notes add -f -F -` of the old lines plus the new one),
reading one, listing them and `git notes merge` are all local. Push and fetch need credentials and the network. Running
them from tierline would break the offline invariant and decision D-261210 (data from a remote comes in as a file or
ref the caller fetched). Git also does not transfer `refs/notes/*` by default, so the caller needs explicit refspecs
anyway (**moderate**). The caller's sequence:

```bash
git fetch origin refs/notes/tierline:refs/notes/remotes/origin/tierline
tierline record merge refs/notes/remotes/origin/tierline   # local: git notes merge -s cat_sort_uniq
git push origin refs/notes/tierline                         # rejected? fetch, merge, push again
```

**Commands.**

- `record add --tier T --result pass|fail [--commit REF] [--deferred ID...] [--run-s S] [--machine ID]` prints
  the line it wrote.
- `record check REF --tier T`: exit 0 when a pass record exists for the commit or its tree. It prints JSON with the
  matching records and `deferred`.
- `record merge REF`.
- `proof --records` replaces `--runs` for `time` and feeds `deferred`.

**Options.**

- **A (recommended).** Notes, with tierline doing only local git work.
- **B.** tierline runs `git push/fetch` itself behind a `--sync` flag. Rejected: it adds network and credentials
  to an offline tool.
- **C.** A record file on a branch or in the repo. Rejected: it adds commits and conflicts, and dirties trees.

**Risks.**

- A rebase drops notes unless `notes.rewriteRef` is set (**strong**, docs). The `tree` match covers the usual case.
- Two writers on one machine can race between reading and writing a note: last write wins, so one record is lost.
  This happens rarely and is visible, because the gate runs again.

## Also

- **`tierline adopt`** (extends `init`) is for a repo that already has hooks and a justfile. It writes
  `dev-flow.toml` and finds the tiers from what is there:
  - T0 from the commit-stage hooks;
  - T2 from a recipe named `q-check`, `check`, `gate` or `ci`; if there is none, T2 is reported and not guessed.

  It adds the `dev-flow` hook only by appending a `- repo: local` item when `repos:` is the last top-level key of the
  config. In any other layout it prints the snippet and changes nothing, so the YAML is never rewritten and the
  comments stay. `--dry-run` is the default and `--write` applies the change.
- **`latest` lint.** `tierline check --latest 0.4.1`, or a `pins-fresh` rule under `--warn`, compares the `tool` pin
  in `dev-flow.toml` and the hook and workflow pins with a version the caller supplies. It reports `behind: major|minor|patch`.
  It stays offline: the caller asks the package index. Without `--latest` the rule is `n-a`.

## Studied and not taken

- nx `affected` and turborepo `--affected`/`--filter=[a...b]` work on a project graph: changed packages plus their
  dependents. Hooks have no graph, so their idea of "global inputs force everything" became `full-on`. Turborepo's
  shallow-clone fallback to running everything became the missing-merge-base rule.
- bazel-diff hashes every target's inputs: exact, but it needs declared inputs (option C above).
- prek `--skip` or `SKIP=` with a complement list: it goes stale, and the gate wiring already forbids `SKIP`.
- `fancy-regex` for Python-compatible patterns: a new dependency for rare patterns, which the fallback already covers.

## Build order (by minutes saved per week)

1. **`select` core and CLI**: pure selection in `tierline-core` over (config, change list), with git in the binary.
   Tests: fixture configs × diffs, covering a deletion-only match, both sides of a rename, `always_run`, top-level
   `exclude`, stage filtering, a regex that does not compile, `types` that are unknown, `full-on`, and no
   merge-base. Saves the most time: most landings touch a few hooks' files (**weak** until measured).
2. **`record add/check/merge`**: tests run a temporary git repo, check merge idempotence (the same line twice
   leaves one) and the tree match. A selective T2 needs this before it is trusted, because the `deferred` list must
   live somewhere.
3. **`proof` conditions `deferred` and `--records`**: fixture notes, plus a nightly that is green and one that is
   red.
4. **`shard`**: tests cover the known LPT example, the budget-to-N search, unmeasured hooks and the core cap.
   Saves time on full runs (nightly, release).
5. **`latest` lint**: tests check the version comparison and that the rule is `n-a` without the flag.
6. **`adopt`**: tests cover the append-safe layout and the refused layout, and that the result passes `check`.

Each step updates the README, `agent-help` and the CHANGELOG. `ARCHITECTURE.md` changes at step 2: notes are a new
store.

## Sources (read 2026-12-17)

- pre-commit `git.py` and `commands/run.py`: https://github.com/pre-commit/pre-commit/tree/main/pre_commit
- prek CLI reference: https://prek.j178.dev/reference/cli/ ; prek 0.3.9 `git.rs`: https://docs.rs/crate/prek/0.3.9/source/src/git.rs
- git-notes: https://git-scm.com/docs/git-notes
- LPT scheduling: https://en.wikipedia.org/wiki/Longest-processing-time-first_scheduling ; https://arxiv.org/pdf/1801.05489
- nx affected: https://nx.dev/concepts/affected ; nx global inputs: https://nx.dev/docs/reference/deprecated/global-implicit-dependencies
- turborepo: https://turborepo.dev/docs/guides/skipping-tasks ; https://vercel.com/academy/production-monorepos/filtering-git-based
- bazel-diff: https://pkg.go.dev/github.com/Tinder/bazel-diff
