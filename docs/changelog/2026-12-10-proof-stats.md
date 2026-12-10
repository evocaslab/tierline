# feat/proof-stats

## What changed

- `tierline proof`: six offline conditions (installed commit hooks, landing gate, daily nightly, gated release,
  flow model, recorded times) that say whether the flow is really followed. What cannot be shown is never `ok`:
  script and hook readings are narrow, a shallow clone or a record with missing fields is `unknown`.
- `tierline stats`: release and deploy tags per week, and landing speed per repository from a JSON-lines ship log;
  a number whose field is missing is `n/a`.
- Control characters in text taken from a repository or a log are written out, and `git` is run with
  `log.showSignature=false`.
- The method (flow, gate tiers, what each command enforces) is in `docs/methodology/`.

## Tests

- Fixture repositories for each `proof` condition, each way it could pass falsely, and the `stats` report over a
  ship log.

## Skipped

- Reading a nightly or required checks over the network: the caller saves the JSON and passes the file.
- `time` does not write run records for `proof`; the caller's wrapper does.
