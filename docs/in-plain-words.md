# tierline in plain words

**One-sentence answer:** `tierline` checks that a project runs the right safety checks at the right time—quick checks
while you work, full checks before changes join the main copy, and deep checks on a regular schedule—so small mistakes
are caught early without slowing everyone down.

Before you pull out of the driveway, you glance at your mirrors and fasten your seatbelt so obvious problems are caught
right away. Before a long road trip, you check the tires, oil, and brakes so nothing fails when everyone is counting on
the ride. Once a season, a mechanic puts the car on a lift to inspect the deeper parts you cannot easily check at home.
Doing the full mechanic inspection every morning would keep you from ever leaving the house, while skipping it
altogether would let hidden wear turn into a breakdown. This tool acts like a shop inspector for that routine,
verifying that every check station is wired up, finishes on time, and has not been quietly switched off.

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
