# Gate tiers

Where each check runs. The aim: the earliest tier that can run a check fast and reliably, and no later tier repeating
it without a reason. The flow around the tiers is in [dev-flow.md](dev-flow.md).

| Tier | When | What belongs there | Blocks | Enforced by |
| --- | --- | --- | --- | --- |
| T0 | commit | formatters, linters, secret scan, on the changed files; seconds | the commit | `check` (`tiers`: a commit-stage hook), `proof` (`t0`: installed) |
| T1 | push | the full gate run early; may be advisory | nothing, if advisory | `check` (`tiers`: named or "none") |
| T2 | landing | the full gate on the branch merged with the trunk: types, unit and integration tests, build | the landing | `check` (`tiers`, `ci`), `proof` (`t2`) |
| T3 | after the merge | full end-to-end and other slow suites on the trunk | the next release | `check` (`tiers`: named or "none") |
| T4 | periodic | audits, dependency and drift checks, mutation tests; they file work | a release | `proof` (`t4`) |

## What goes where

- A check goes before the merge only if it is fast and gives the same answer every run. A flaky or slow one moves to a
  later tier and gets a work item; it is never retried into green. Not enforced.
- Heavy end-to-end runs stay out of the landing gate, or run there only for the paths that need them. `check` (`tiers`)
  fails an unselected end-to-end recipe or hook in the landing tier.
- A cheap check runs before an expensive one, so a typo does not cost a full test run. Not enforced.
- A red trunk stops new landings until it is fixed or reverted. Not enforced.
- Weakening a gate (a skipped test, a raised limit, a suppression) is its own visible decision: say why in the commit.
  Not enforced, except that a budget looser than the default needs `[[override]]` with a `reason`.

## Budgets

A tier that grows past its [budget](dev-flow.md#time-budgets) is a defect of the tier: make the check faster, select by
changed paths, or move it later. About 10 seconds is where a person's attention goes elsewhere, which is why the commit
tier is short.

## Sources

Read 2026-12-06 and 2026-12-07:

- [Software Engineering at Google, ch. 23](https://abseil.io/resources/swe-book/html/ch23.html): only fast, reliable
  checks before submit; batches and culprit finding after.
- [Continuous Integration](https://martinfowler.com/articles/continuousIntegration.html), Martin Fowler: a fast commit
  build and a slower second stage.
- [Response time limits](https://www.nngroup.com/articles/response-times-3-important-limits/), Nielsen Norman Group.
- [Test encyclopedia](https://bazel.build/reference/test-encyclopedia), Bazel: time limits by size class.
