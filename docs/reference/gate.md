# Running the gate

`tierline select` and `tierline run`: which hooks run, in what order and side by side. Overview: [README](../../README.md).

## Run only the hooks a change needs

`tierline select [DIR] --base REF` reads `.pre-commit-config.yaml` and the changes since `merge-base(REF, HEAD)`, work
not yet committed included, and prints which hooks they concern. It runs none of them. `DIR` is the root of the
checkout.

```bash
tierline select --base origin/main                        # stages pre-commit and pre-push, commands for prek
tierline select --base origin/main --stage pre-commit --runner pre-commit   # one call per hook id
```

```json
{"schema_version":1,"base":"<sha>","head":"<sha>","mode":"selective","reason":null,"selected":[{"id":"ruff","why":"files: src/app.py"}],"unknown":[],"skipped":["docs"],"command":[["prek","run","--all-files","ruff"]]}
```

Run every argument vector of `command` in order; each must pass, and an empty list means nothing has to run. The named
hooks run on all files: the selection picks hooks, not files. `--stage` (repeatable) is `pre-commit`, `manual` or
`pre-push`. A deleted file and both names of a rename count as touched. A hook is selected when:

- it has `always_run`, or has no `files` and anything changed;
- a touched path passes the `files`/`exclude` of the config and of the hook, and its `types` (decided by extension);
- a touched path is named in its `entry` or `args`.

A hook the config cannot decide (a pattern that only Python can read, a type that needs the file's content) is listed
under `unknown` and runs too. `mode` is `full`, with a `reason`, and every hook runs when there is no merge base, the
config cannot be read, is `prek.toml`, is nested or has a `repo: meta` hook, a submodule changed, or a changed path is
`prek.toml`, `dev-flow.toml`, `.gitmodules`, a lockfile or matches `[select] full-on` (an edit of the root
`.pre-commit-config.yaml` or `.yml` is compared hook by hook and stays selective, unless a top-level key other than
`repos` changed or a side cannot be read):

```toml
[select]
full-on = ["^codegen/", "^tests/fixtures/"]   # regular expressions, added to the built-in ones
```

A regular expression that cannot be read is refused.

A **zone** says which paths a hook looks at, so a change elsewhere need not run it:

```toml
[select]
mode = "shadow"        # the default: report `would_skip`, skip nothing; "enforce" skips
unmapped = "run"       # the only value: a path no zone names runs every zoned hook

[select.zones.rust]    # the zone name is the hook id, unless `hooks` lists ids
needs = ["\\.rs$", "^Cargo\\."]
safe = ["^docs/"]
```

A zoned hook is skipped only when every changed path is named by some zone (`needs` or `safe`) and none matches the
`needs` of a zone of that hook. An `always_run` hook, a symlink and a submodule are never skipped, and a full run
ignores zones. `select --shadow` reports only, whatever the file says. A zone may set its own
`mode = "shadow" | "enforce"`, which overrides `[select] mode`; `select` prints each zone's effective mode as
`zone_modes`.

`needs` and `safe` also accept `zone:<name>` references beside regexes, resolved from the repo's zone file
(`structure.yaml` at the repo root by default; override with `[select] zone-file = "path.yaml"`):

```yaml
zones:
  docs:
    owner: docs-team   # extra keys (owner, test, generated, description) are ignored
    paths: ["^docs/"]
  rust:
    paths: ["\\.rs$", "^Cargo\\."]
```

```toml
[select]
zone-file = "structure.yaml"

[select.zones.rust]
needs = ["zone:rust"]
safe = ["zone:docs"]
```

File order matters: the first zone whose `paths` regex matches a path wins, and `zone:<name>` matches only paths whose
winning zone is `<name>`. When no zone uses a `zone:` reference, the zone file is not read. With a `zone:` reference:

- if the zone file is missing, unreadable or invalid, or a `zone:<name>` does not exist in it, `tierline check` fails
  and `tierline select` never skips on it (the hook runs);
- `tierline check` fails when a zoned entry using any `zone:` reference leaves a zone of the file out of both `needs`
  and `safe` (entries with only regexes are unaffected);
- `map_id` covers the resolved zone definitions from the zone file, so editing, reordering, adding or removing a zone
  invalidates shadow evidence.

### From shadow to enforce

A zone is enforced on evidence. While zones only report, `run --base` keeps in its record the name of the zone map and
the hooks the map would have skipped; a caller with its own runner saves the answer of `select` and gives it to
`record add --selection FILE`, with the results in `--hooks`. Then:

```bash
tierline shadow                      # one line for the verdict and one per zoned hook; exit 1 until all are ready
tierline shadow --days 14 --min-trees 20 --since 2026-12-18 --json
```

A hook is ready when no would-be skip of it failed, at least `--min-trees` distinct trees (10) passed it where the
map would have skipped it, those runs cover `--days` days (7), and a `[periodic.<name>]` tier that blocks a release or
a deploy covers it. A hook that was narrowed, skipped or not recorded proves nothing. A change of `full-on` or of a
zone starts the evidence again; a change of `mode` does not. `check` refuses `mode = "enforce"` for a zoned hook that
no such periodic tier covers. The verdict is only as good as the records, which are not signed: fetch and merge the
records of the other machines first.

A cargo hook can be **narrowed** to the workspace packages a change reaches; off unless its id is listed:

```toml
[select.narrow]
cargo = ["cargo-test"]
```

The answer of `select` then has `"narrowed":[{"id":"cargo-test","args":["--package","app","--package","core"]}]`: the
changed members and every member that depends on them by `path`, read from the `Cargo.toml` files (no
`cargo metadata`, no network). `tierline run --base` gives the hook the `args` in `TIERLINE_PACKAGES` (unset for a
whole run), so its entry has to read it:

```yaml
entry: sh -c 'cargo test --locked ${TIERLINE_PACKAGES:---workspace}'
```

What `command` of `select` holds for a narrowed hook depends on `mode`, which is separate from `[select] mode` of
the zones:

```toml
[select.narrow]
cargo = ["cargo-test"]
mode = "enforce"       # the default is "shadow"
```

- `"shadow"`: `command` runs the whole hook; `narrowed` only reports what could be left out.
- `"enforce"`: `command` runs only the narrowed packages. Each narrowed hook gets a call of its own that starts with
  `env`, `TIERLINE_PACKAGES=--package app --package core` (one argument), followed by the runner call. The other picked
  hooks stay whole. `select --shadow` gives the `"shadow"` commands.

`run --base` hands over the packages in both modes, and records a narrowed hook as deferred, so its pass is never
carried as a full one. A caller that runs the `"enforce"` commands itself and records them has to name each narrowed
hook with `record add --deferred ID`: `--selection` does not do it.

A hook is not listed in `narrowed`, and stays whole, when a changed path
is not inside a member (the root `Cargo.toml` and `Cargo.lock` included), is a build script or a symlink, or when the
workspace cannot be read (`[patch]`, `[replace]`, `**` in `members`). A path that a zone of the hook calls `safe` is
left out. A crate that reads another crate's files without depending on it (`include_str!`) is not seen: keep a full
run in a periodic tier.

A zone with `requires-periodic` counts only a record that names this host: run that tier with
`tierline run --record-host`. The name goes into the note, which is as public as the remote it is pushed to.

A **periodic tier** runs on a clock instead of on each change:

```toml
[periodic.weekly]
command = "just q-weekly"
cadence = "weekly"     # merge, daily, weekly or monthly
max-age = 691200       # seconds
blocks = "release"     # release, deploy or nothing
covers = "all"         # or a list of hook ids
```

`record add --tier weekly` records its runs, and `proof --records` fails when a tier that blocks something has no pass
on the default branch within `max-age`, or its newest record there is a failure.

Version 0.3.3 and older refuse a `dev-flow.toml` with `[select]`; 0.4.0 takes only `full-on` (`narrow` and zones need 0.5.0 or newer, `narrow.mode` needs 0.7.0 or newer). The manifest of a remote hook is not read (no
network): set `stages` in the config for a hook that does not belong to every stage. A hook that reads files outside
its `files` needs a `full-on` entry or a wider pattern, and a periodic full run catches what slips through.

## Gate scopes by path

`tierline plan [DIR] --base REF [--json]` reads the files committed since the merge base and names the gate they need.
It runs nothing.

```toml
[[gate.scopes]]        # narrowest first: the first scope that matches a path takes it
name = "docs"
paths = ["README.md", "docs/**"]
command = "just q-docs"
```

The plan is the full gate (`[tiers] T2`) when no scope is declared, when any path matches none, and for lockfiles,
workflows, hook configs, `dev-flow.toml`, `.cargo/` and the root build and lint files, whatever the globs say. It is
an error when the full gate is needed and `T2` names no command. Uncommitted changes are not read. When
`[[gate.scopes]]` are declared, an empty diff has no command; without them, even an empty diff selects the full gate
with the `T2` command.

## Run the gate

`tierline run [DIR] --tier T` runs the hooks of the `pre-commit` and `pre-push` stages (`--stage` picks others),
one `prek run --all-files <id>` call each, fail-first, and records what each did on `HEAD`.

```bash
tierline run --tier landing                        # every hook; stop at the first red
tierline run --tier push --base origin/main        # only what `select` names; the rest is recorded as deferred
tierline run --tier nightly --keep-going --result run.json   # every failure listed
tierline run --tier landing --dry-run              # the plan as JSON, nothing runs
tierline run --tier landing --shards 3             # three shards side by side
tierline run --tier landing --budget 420           # the fewest shards that fit in 420 s
```

- A run is stopped at twice the limit of its tier (`commit`, `landing`, `release`, `nightly`; other tiers have
  none), counted as `tierline time` counts. Waits inside a hook are not marked, so they count.
- A tree whose full pass of the tier is recorded is not run again: the run says `carried`. `--no-carry` runs it,
  which a hook that reads more than the tree needs (an advisory database, for one).
- The record is written only when the work tree was clean, for a pass also after the run. `SKIP` and `PREK_SKIP`
  are refused.
- `--hooks-log FILE` writes `{"id","result","s"}` lines, the format `record add --hooks` reads.
- A run where no hook ran (all `manual`, deferred, or matching no file) is not a pass: it says so, records
  nothing and exits 1. A hook the runner had no file for is recorded as `skipped`.
- `run --base` whose changes need no hook exits 0, says so and records nothing, so `record check` still refuses the
  commit; give the gate one `always_run` hook when such a change has to be proven.
- Exit codes: 0 pass or carried, 1 a hook failed or none ran, 2 usage, 3 stopped at twice the limit.
- Without `--fix` it fixes nothing and retries nothing: a hook that rewrites files fails, as in `prek`. With `--fix`
  (no shards), the tier's `[fix]` commands run first, a hook that fails and rewrites files is rerun once (a pass if
  it then exits 0 and changes nothing), earlier hooks are rechecked and the changed paths are listed.
- With `--shards` or `--budget` the hooks are split as `shard` does it, by the times of the last 20 records,
  and the shards run side by side. A line of output starts with its shard, as in `[2]`, and each hook has a log in
  `.git/tierline/run/`. The first red of any shard stops the others, unless `--keep-going`; a hook stopped that
  way is recorded as skipped. Each shard counts its own time against twice the limit. Without process groups
  (not Unix) stopping ends the runner and not all it started.
- One call runs one hook, so the `priority` of `prek` has no effect here. Hooks that rewrite files can make a
  hook that runs beside them report changed files: put them in one lock group, or run without shards.

## Fail-first order

`run` (by default) and `select` and `shard` (with `--order fail-first`) put first the hooks that are likely
to fail soonest for the least time, from the per-hook results of the tier records:

1. hooks that failed in the newest record of a commit among the last 20 of the branch;
2. then by (failures in the last 20 records + 1) / (median seconds of the passes, rounded up, + 1), the higher
   first. A hook never seen passing counts as the slowest one.

Equal hooks keep the order of the config, and without per-hook results (or with `--order config`) nothing
moves. `select` then prints one command for each hook; `shard` orders the hooks inside each shard.

## Hooks that must not run side by side

Hooks that share a build folder or another resource go into one shard:

```toml
[run.locks]
cargo = ["clippy", "cargo-test"]
```

Groups that share a hook join. `run` and `shard` read the key; a release without it refuses the file.

`run` also holds each lock of a hook while the hook runs, against every other `run` in the same repo: in another
worktree, of any tier. The one that waits says who holds it, and `lock e2e: taken` when its turn comes:

```text
lock e2e: waiting, held by pid 4242 in /home/me/app/.worktrees/fix (tier landing, e2e)
```

The wait counts against no limit and is left out of the recorded seconds. The locks are files under the git
folder the worktrees share (`tierline/locks/`); the system frees those of a run that dies. Separate clones do not see
each other, and a hook that itself calls `run` for a lock it holds waits for ever.

## Split the hooks into shards

`tierline shard [DIR]` splits the hooks of `.pre-commit-config.yaml` into shards that can run side by side, from times
you measured. It runs no hook. `FILE` of `--times` is JSON lines, one per hook id:

```json
{"hook":"clippy","s":310.5,"cores":8}
{"hook":"ruff","s":4.2,"cores":1}
```

`s` is the seconds of one call (your p50 or p90); `cores` is 1 when absent.

```bash
tierline shard --times times.jsonl --budget 420 --cores 16   # the fewest shards that meet 420 s
tierline shard --times times.jsonl --shards 3 --cores 16     # 3 shards; add --budget to judge them
tierline shard --times-from-records 20 --shards 3 --cores 16   # times from the tier records, no FILE
tierline shard --times times.jsonl --shards 3 --cores 16 --deferred docs links   # without what `select` skipped
```

```json
{"schema_version":1,"budget_s":420.0,"cores":16,"makespan_s":310.5,"within_budget":true,"shards":[{"hooks":["clippy"],"predicted_s":310.5,"command":[["prek","run","--all-files","clippy"]]},{"hooks":["ruff"],"predicted_s":4.2,"command":[["prek","run","--all-files","ruff"]]}],"unmeasured":[]}
```

The longest hooks are placed first, each in the shard with the least work. Run the shards side by side and the
`command` vectors of a shard in order; a shard keeps the hooks in config order (`--order fail-first` changes
that), and the hooks of a `[run.locks]` group share a shard. `--stage` and `--runner` are those of
`select`. `--deferred` takes the `skipped` list of a `select` run with the same stages. The exit code is 0 also when
the budget is not met.

- `--budget` without `--shards` takes the fewest shards within it, at most `--cores` divided by the most cores one hook
  needs. `--shards` is kept as asked, except that no shard is empty.
- A hook without a time counts as the largest measured one and is listed under `unmeasured`.
- `within_budget` is `true` only when every hook is measured, `makespan_s` fits and the cores hold the shards. With no
  time at all `makespan_s` is `null`.
- A times line that is not such a row is refused (exit 2), and so is a config that does not name every hook (none,
  unreadable, `prek.toml`, nested).

Shards of one checkout share its files and build locks: hooks that rewrite files or use one build folder can wait for
or break each other, and order holds only inside a shard.
