# Landing gate for new repositories (run-adoption-template)

## Changed

- `tierline init` now writes a `q-check` recipe that calls `tierline run --tier landing`. The generated
  `release` recipe still depends on `q-check`.

## Tests

The init test checks the recipe for all four supported kinds and runs `tierline check` before and after the first commit.

## Skipped

Existing repositories migrate separately under [phase 5](../design/run.md) of B-261218-run-adoption-template.
