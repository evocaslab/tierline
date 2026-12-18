# Time limits

`tierline time` on a loaded machine, waits and callers with their own limits. Overview: [README](../../README.md).

## Time limits on a loaded machine

`load-fair = true` in `dev-flow.toml` (default `false`; since 0.3.1, and 0.3.0 refuses the key)
makes `tierline time` count load-fair. While the 1-minute load is above the CPU count, a wall second counts as
`(cpus / load)^2` seconds, never less than 0.25. The warning and the stop (twice the limit) then go by the counted
seconds, so a stuck run is still stopped at 8 times the limit in wall time. The messages name both the wall and the
counted ("fair") seconds; when the load cannot be read, wall seconds are counted and the message says so. The limits
themselves do not change.

A time-limit stop, with or without `load-fair`, names the step that ran longest (from the process table; `unknown`
where there is none) and reminds you that a gate which already passed on this tree needs no second run: carry the PASS
record and re-ship.

## Waits that do not count

A run that waits for its turn (a lock, a seat, a queue) is not slow. `tierline time` leaves waits out of the counted
seconds only when told how to see them:

- `--wait-log FILE` (repeatable) with `--wait-open TEXT` and `--wait-done TEXT`: the run waits while, in any such log,
  the last `open` text comes after the last `done` text. A log that is not there says nothing.
- `--wait-queue DIR` (repeatable): a file in `DIR` whose name ends in `-<pid>`, for a process of the run, says that
  this process waits. The run waits only while it runs nothing else: a `tee` or `cat` next to the waiter or one of its
  ancestors (as in `stage 2>&1 | tee log`) does not count as running. A part of `DIR` that is just `*` stands for every
  subfolder. It needs a process table, so it sees nothing on Windows.

The process tree and the logs are read about twice a second, so a wait is measured to that precision. Waited seconds
count neither against the limit nor against the 8x wall ceiling of `load-fair`; a warning or a stop then names the wall,
waited and counted seconds, and a run over the limit only by its waits gets a `note`.

`--result FILE` writes one JSON object about a finished run, stopped or not, for a caller that records it (not written
when the command cannot start):

```bash
tierline time --tier landing --wait-log gate.log --wait-open "waiting for a seat" --wait-done "seat taken" \
    --wait-queue /run/my-gate/queue --result result.json -- just q-check
```

```json
{"run_s":41.2,"schema_version":1,"slowest_step":{"name":"cargo nextest","seconds":30.0},"stopped":false,"tier":"landing","wall_s":95.6,"waited_s":54.4}
```

`run_s` is the counted seconds, the field `proof --runs` reads together with `tier`; the caller adds `ts` and `repo`.

## A caller with its own limits

A script that already has its limits, or runs one landing in several steps, gives them to `time`:

- `--limit S`: the limit in seconds, instead of the one of `dev-flow.toml`; it may be looser than the shared limit.
  `load-fair` still comes from `dev-flow.toml`, and a refused file is still refused.
- `--spent S`: counted seconds that earlier steps of the same run used. They count against the limit, the warning and
  the stop (a step after all the time is used gets about half a second, to show a wait it starts with). The `run_s` of
  `--result` stays this step's own seconds: add it to `S` for the next step. Each step still has its own 8x wall
  ceiling under `load-fair`.
- `--warn-only`: never stop; say once on stderr, while the run goes on, that it is over twice the limit.
- `--keep-if-exists FILE`: once `FILE` exists (say the script has started to publish), never stop, and warn as with
  `--warn-only`. The file is looked for about twice a second, and once more with the run paused before a stop. A file
  left by an earlier run keeps the run from the start: remove it first.
- `--long TEXT=S` (repeatable): when a process of the run has `TEXT` in its command line (arguments joined by spaces),
  the limit is at least `S` from then on. It only raises the limit, also one of `--limit` or of an `[[override]]`.
  `--result` then has `long_seen`: give the longer limit with `--limit` to the next step. A step shorter than the
  half second between two looks can be missed, and on Windows no command line is seen.

```bash
tierline time --tier landing --limit 180 --spent 41.2 --long "cargo test=420" --result step.json -- just q-check
```
