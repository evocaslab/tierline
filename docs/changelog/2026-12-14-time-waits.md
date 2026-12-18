# feat/time-waits

## What changed

- New: `tierline time` can leave waits out of the counted seconds: `--wait-log FILE` with `--wait-open TEXT` and
  `--wait-done TEXT` (marker lines in logs), and `--wait-queue DIR` (tickets `...-<pid>` of processes of the run). A
  warning or stop then names wall, waited and counted seconds. Without the flags nothing changes.
- New: `tierline time --result FILE` writes one JSON object: `run_s` (counted), `wall_s`, `waited_s`, `stopped`,
  `slowest_step`.

## Tests

- `tests/waits.rs`: log markers open, done and missing; a queue ticket with a passive reader and with a running step
  beside it; a `*` folder; the result file; unchanged lines without the flags. The process-table rule has unit tests.

## Skipped

- The sampling is about twice a second and the unsampled end of a run is counted.
- Queue tickets are not seen on systems without a process table; the queue tests run on Linux and macOS.
