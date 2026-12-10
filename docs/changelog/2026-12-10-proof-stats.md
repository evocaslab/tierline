# feat/proof-stats

## What changed

- `tierline proof`: six offline conditions (installed commit hooks, landing gate, daily nightly, gated release,
  flow model, recorded times) that say whether the flow is really followed.
- `tierline stats`: release and deploy tags per week, and landing speed per repository from a JSON-lines ship log.
- The method (flow, gate tiers, what each command enforces) is in `docs/methodology/`.

## Tests

- One fixture repository per `proof` condition that fails with its line, and the `stats` report over a ship log.

## Skipped

- Reading a nightly or required checks over the network: the caller saves the JSON and passes the file.
- `time` does not write run records for `proof`; the caller's wrapper does.
