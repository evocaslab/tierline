---
id: D-261217-ommascore-verdict-not-timing
status: accepted
date: 2026-12-17
reopen_when: a `check-result` record can carry a duration, or a user of tierline asks for a score in its output
---

# OmmaScore judges this repo in CI; tier times stay outside it

## Context

tierline measures tier times (`tierline time`, `tierline stats`). [OmmaScore](https://github.com/evocaslab/ommascore)
turns check results into a health score and an accept or reject verdict. The question was whether tierline should use
it for the tier-time statistics, and which of its numbers deserve a README line.

## Drivers

- A dependency needs a measured gain.
- A README number must come from a real run and stay true.

## Considered options

| Option | Fits the drivers | Cost | Hard to undo | Evidence |
| --- | --- | --- | --- | --- |
| **Keep the CI verdict and `check --format ommascore`** (chosen) | yes | none new | no | `.github/workflows/ci.yml` |
| Feed tier times into OmmaScore | no: a record has no duration | a time-to-outcome mapping | no | `check-result-1` schema |
| Publish health or verdict as a README badge | not yet: nothing publishes the value | a publishing step | no | `verdict --format badge` |

## Decision

No for tier-time statistics: a `check-result/1` record holds an outcome, a weight and a confidence, not a duration,
so OmmaScore would add nothing to what `tierline stats` reports. No OmmaScore number in the README: the
"uses OmmaScore" badge already says it runs, and the CI badge already fails on a reject or undecidable verdict.

## Consequences

- Good: no new dependency, and no number that can go stale.
- Bad: a reader does not see the health score without opening a CI run.

## Confirmation

The `ci` workflow pipes `tierline check --format ommascore` and the dossier records into
`ommascore verdict --policy strict@1`.
