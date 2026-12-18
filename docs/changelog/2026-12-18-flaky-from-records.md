# Flaky hooks from the records (flaky-from-records)

## Added

`tierline flaky` reports hooks that failed and later passed on unchanged trees, with tree counts and failed
hook seconds. It supports `--since` and `--json` and exits successfully even when it finds flakes.

Fixture notes cover changed trees, retries, timestamps and date filtering for B-261218-flaky-from-records.
