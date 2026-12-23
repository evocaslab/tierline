# Gate tiers

Where each check runs. The aim: the earliest tier that can run a check fast and reliably, and no later tier repeating
it without a reason. The flow around the tiers is in [dev-flow.md](dev-flow.md).

## In plain words

**One-sentence answer:** Gate tiers sort a project's safety checks by speed and cost—running quick checks when you save
work, full checks before changes join the main copy, and slow, deep checks on a schedule—so mistakes are caught early
without holding up daily work.

Before you pull out of the driveway, you glance at your mirrors and fasten your seatbelt so obvious problems are caught
right away. Before a long road trip, you check the tires, oil, and brakes so nothing fails when everyone is counting on
the ride. Once a season, a mechanic puts the car on a lift to inspect the deeper parts you cannot easily check at home.
Doing the full mechanic inspection every morning would keep you from ever leaving the house, while skipping it
altogether would let hidden wear turn into a breakdown. Sorting checks into stages by how fast and dependable they are
keeps daily driving smooth while still catching deep problems before they cause trouble.

**A tiny example:** Suppose you fix a spelling mistake in a help message and update a small calculation.

- **At commit:** Fast checks inspect only the files you touched—fixing formatting, catching obvious typos, and scanning
  for accidental secrets—in a few seconds so you can save your work right away.
- **At landing:** Before your change joins the main branch, the full suite merges your branch with the latest main code
  and runs type checks, unit and integration tests, and the full build.
- **After the merge:** Slower end-to-end suites can run on the main branch without holding up daily work (or a project
  can explicitly mark this stage `"none"` when it has none).
- **On a schedule:** Periodic runs—such as dependency audits, drift checks, or a nightly suite—confirm the whole
  project stays healthy on a clock and file follow-up work; a failing or stale record blocks tagging a release.

**Where the analogy breaks:**

- **Software changes combine with other people's work:** A car only has one driver at a time, whereas two separate code
  changes that each pass on their own can break when merged together—which is why the landing check tests your branch
  already merged with the main copy.
- **Checks can be flaky, not just slow:** A mechanic's lift gives the same answer twice in a row, while some software
  tests fail randomly; unreliable checks belong in later stages with a follow-up fix rather than blocking every save.
- **Some stages are optional or advisory:** Every car needs brakes checked, but a project can explicitly mark
  push-time or post-merge stages as `"none"` or advisory—as long as the choice is written down instead of silently
  missing.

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
