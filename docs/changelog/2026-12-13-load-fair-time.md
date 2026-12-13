# load-fair-time

## Changed

- New: `load-fair = true` in `dev-flow.toml` (default `false`) makes `tierline time` count a wall second of a machine
  loaded above its CPU count as `(cpus / load)^2` seconds, at least 0.25. A stuck run still stops at 8 times the limit
  in wall time, and the messages name both wall and fair seconds. The limits do not change. 0.3.0 refuses the key.
- A time-limit stop names the slowest step and says that a gate already passed needs no rerun.

## Tests

- The weight at several loads and its floor, the key's parsing, step names, and `time` with a fake load reading
  (`TIERLINE_LOAD="<load> <cpus>"`), the 8x ceiling included.

## Skipped

- Naming the slowest step is tested on Linux only; macOS reads the table from `ps`, other systems name `unknown`.
