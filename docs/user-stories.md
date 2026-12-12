# User stories: tierline

Reviewed against the code on 2026-12-10.

One entry per goal a person or agent reaches with `tierline`, with the Given/When/Then lines that confirm it. Status:
`built` (the behaviour exists and a test covers it), `planned`. The code map is in [ARCHITECTURE.md](../ARCHITECTURE.md);
the commands are in the [README](../README.md).

## Index

| Id | Goal | Actor | Status |
| --- | --- | --- | --- |
| US-1 | see where the repository does not run its declared flow | developer | built |
| US-2 | fail a CI job when the gate wiring is broken | CI job | built |
| US-3 | stop a gate command that runs far over its time budget | git hook | built |
| US-4 | keep backlog item files out of a repository that tracks them elsewhere | maintainer | built |
| US-5 | see whether the flow is really followed, not only declared | developer | built |
| US-6 | see how fast work lands and ships | maintainer | built |

## US-1: see where the repository does not run its declared flow

```yaml
schema: 1
id: US-1
actor: developer
goal: see where the repository does not run its declared flow
why: so that a tier I rely on is not silently missing
status: built
accept:
  - gwt: "Given a repository whose `dev-flow.toml` and recipes agree, when I run `tierline check`, then no rule is reported broken and the exit code is 0."
    test: the_good_repo_passes_every_rule
  - gwt: "Given a tier names a recipe or hook that does not exist, when I run `tierline check`, then the broken rule is named and the exit code is 1."
    test: each_tier_names_something_that_exists
proof:
  cmd: tierline check
```

## US-2: fail a CI job when the gate wiring is broken

```yaml
schema: 1
id: US-2
actor: CI job
goal: fail a CI job when the gate wiring is broken
why: so that a check that was switched off stops the build
status: built
accept:
  - gwt: "Given the repository declares a pinned `tierline` version, when the hook or the CI job that runs the check is missing, then `tierline check` reports the `wiring` rule and exits 1."
    test: wiring_needs_the_pin_the_hook_and_the_ci_job
  - gwt: "Given the hook runs the check with `--warn` or skips it, when `tierline check` runs, then the hook does not count as wired."
    test: a_hook_run_that_skips_or_only_warns_is_not_wired
proof:
  cmd: tierline check --json
```

## US-3: stop a gate command that runs far over its time budget

```yaml
schema: 1
id: US-3
actor: git hook
goal: stop a gate command that runs far over its time budget
why: so that a stuck check cannot hold a commit or a landing for ever
status: built
accept:
  - gwt: "Given a tier budget, when `tierline time --tier commit -- CMD` runs a command over the limit, then it warns, and the command's exit code is passed through."
    test: time_warns_over_the_limit
  - gwt: "Given the command runs past twice the limit, when `tierline time` stops it, then everything it started is stopped and the exit code is 124."
    test: time_stops_the_group_over_twice_the_limit
proof:
  cmd: tierline time --tier commit -- true
```

## US-4: keep backlog item files out of a repository that tracks them elsewhere

```yaml
schema: 1
id: US-4
actor: maintainer
goal: keep backlog item files out of a repository that tracks them elsewhere
why: so that there is one list of open work
status: built
accept:
  - gwt: "Given a repository that keeps its items elsewhere, when an item file is listed or staged and `tierline backlog-files --staged` runs, then it is refused with a non-zero exit code."
    test: backlog_files_fail_when_listed_or_staged
proof:
  cmd: tierline backlog-files --staged
```

## US-5: see whether the flow is really followed, not only declared

```yaml
schema: 1
id: US-5
actor: developer
goal: see whether the flow is really followed, not only declared
why: so that a hook that was never installed or a red nightly does not pass for a gate
status: built
accept:
  - gwt: "Given hooks installed, a gate, a green nightly and timed runs within budget, when `tierline proof` runs with the record files, then every condition is ok and the exit code is 0."
    test: a_repo_that_follows_the_flow_is_proven
  - gwt: "Given the pre-commit hook is not installed, when `tierline proof` runs, then `t0` fails and the exit code is 1."
    test: t0_needs_an_installed_hook_that_runs_the_config
  - gwt: "Given a release recipe that does not stop at a red gate, when `tierline proof` runs, then `release` is not ok."
    test: release_needs_the_gate_before_the_release_step
proof:
  cmd: tierline proof
```

## US-6: see how fast work lands and ships

```yaml
schema: 1
id: US-6
actor: maintainer
goal: see how fast work lands and ships
why: so that a slower gate or landing is seen in numbers
status: built
accept:
  - gwt: "Given release tags and a ship log, when `tierline stats --log FILE` runs, then it reports tags per week and attempts, failures and minutes to land per repository."
    test: stats_reads_tags_and_a_ship_log
proof:
  cmd: tierline stats
```
