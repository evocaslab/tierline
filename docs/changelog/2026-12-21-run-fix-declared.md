# feat/run-fix-declared

## What changed

- `dev-flow.toml` accepts a `[fix]` table (`T0 = ["cargo fmt"]`, or the tier name such as `commit`). `tierline run
  --tier T --fix` runs those commands first, lists the files they changed, then runs the tier's checks as usual. With
  none declared it says so and runs the checks. A failing fix command stops the run with its exit code and first line.
- `evocaslab-tierline-core`: `flow::FlowFile` has a new public field `fix`.

## Skipped

- `docs/reference/` is not regenerated.
