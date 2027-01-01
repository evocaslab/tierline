# Tier records and verdicts

Records of tier runs as git notes, and the flow check as input of a verdict. Overview: [README](../../README.md).

## Tier records as git notes

A record says that a tier passed or failed on a commit and its tree, so that a run made on one machine can be checked
on another. Records are JSON lines (`tier-record/1`) in the notes of `refs/notes/tierline` (`--ref` names another).

```bash
tierline record add --tier landing --result pass --run-s 312.5 --deferred docs   # HEAD; prints the line
tierline record add --tier landing --result pass --hooks hooks.jsonl             # with each hook's result
tierline record check HEAD --tier landing                  # one JSON object; exit 0 only for a proven full pass
tierline record check HEAD --tier landing --allow-deferred # a selective pass is enough
```

A pass with `ran: 0` (no hook ran) proves nothing, with or without `--allow-deferred`.

```json
{"schema":"tier-record/1","commit":"<sha>","tree":"<sha>","tier":"landing","result":"pass","tool":"tierline <version>","ts":"2026-12-17T10:00:00Z","run_s":312.5,"deferred":["docs"]}
```

Give `--deferred` the `skipped` hooks of a `select` run; without it the record claims that the whole gate ran. No
machine name is written unless `--machine` gives one, or `run --record-host` asks for this host's. tierline runs no network command, so fetch and push are yours:

```bash
git fetch origin +refs/notes/tierline:refs/notes/remotes/origin/tierline
tierline record merge refs/notes/remotes/origin/tierline
git push origin refs/notes/tierline                       # rejected: fetch, merge and push again
```

The fetch fails while the remote has no records: push first. What counts as proof:

- A record counts for every commit with the same tree, and for no other tree.
- A failure cancels every pass of that tree that is not later than it, whatever their tiers. After a failure only a
  pass with nothing deferred counts.
- A pass with no `deferred` list, no readable time or a time more than 5 minutes ahead counts for nothing, and so does
  a line that is no `tier-record/1`.
- `add` refuses a pass of `HEAD` while the work tree has changes.

The records are not signed: whoever can push the notes ref can write a pass. A rebase or an amend leaves a note on the
old commit; the tree match still finds it when the tree did not change.

`hooks.jsonl` is one line per hook, `{"id":"clippy","result":"pass","s":41.2}` (`pass`, `fail` or `skipped`).
The record keeps them as `hooks`; `record check` ignores them, and `shard --times-from-records N` uses the median of
the last N passes of each hook. Version 0.4.0 and older read such a record and drop the list.

A record of a run whose zones only report also has
`"shadow":{"map":"<16 hex>","would_skip":["docs"]}`: `run --base` writes it, and so does `record add --selection FILE`
with the saved answer of `select` for that commit. [`tierline shadow`](gate.md#from-shadow-to-enforce) reads it.
Version 0.5.0 and older read such a record and ignore it.

`tierline flaky [--since YYYY-MM-DD] [--json]` reports each hook that failed and later passed on the same tree.
It reads local notes across tiers and exits 0 even when it finds flakes. The optional start date includes runs
from midnight UTC. Each hook's `count` is the number of distinct `trees`. Its `lost_s` sums the recorded seconds
of all failed attempts before a strictly later pass on those trees. Untimed failures still count.

`proof --records` takes the timed runs of `time` from these records, and adds the condition `deferred`: the newest
commit of the default branch with a green full run (a pass of `landing`, `nightly` or `release` with nothing deferred)
covers all before it, the commits after it are listed as open, and it fails when an open one is older than 36 hours or
a run after the green one failed. It adds `periodic` when a `[periodic.<name>]` tier blocks a release or a
deploy.

## A verdict over the flow and other checks

`tierline check --format ommascore` (since 0.3.1) prints one
[`check-result/1`](https://github.com/evocaslab/ommascore) record per rule, named `dev-flow-<rule>`, with the outcome
`pass`, `fail`, `unknown` or `n-a`, weight 50 and confidence 100. The subject is `origin`'s `owner/name`, else the
folder name; `--subject NAME` sets it. The exit code is that of a plain `check`. tierline does not judge the records:
[OmmaScore](https://github.com/evocaslab/ommascore) does, together with those of any other checker of that subject.

```bash
tierline check --format ommascore . | ommascore verdict --policy strict@1
```
