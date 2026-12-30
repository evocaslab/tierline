---
id: D-261224-tierline-holds-offline-checks-only
status: accepted
date: 2026-12-24
reopen_when: a check of the declared flow cannot be answered without the tool itself asking a remote
---

# tierline holds offline checks of the declared flow, nothing else

## Context

Two commands were added to `tierline` to replace copied shell scripts: `landed` (did a branch reach `origin`'s default
branch) and `branches` (delete merged agent branches). Both run `git fetch`, and one pushes deletions. The mission in
[the brand book](../brand.md) is that one offline command checks that a repository really runs its development flow,
and that the repository's own tools do the work. Neither command does that. They had not been released.

## Drivers

- The mission: one offline command about the declared flow.
- A tool that runs in a commit hook cannot delete anything or need a remote.
- Settle it before the two commands are released.

## Considered options

| Option | Fits the drivers | Cost | Hard to undo | Evidence |
| --- | --- | --- | --- | --- |
| **A program of its own in this workspace** (chosen) | yes | a second program | no, not released | `crates/splitcheck` lives so |
| Keep them in `tierline` as a named exception | no: network and deletions | none now | yes, once released | none |
| Put the copied scripts back | yes | copies drift | no | `no-vendored` exists for this |

## Decision

A command belongs in `tierline` when it answers about the flow the repository declares (its tiers, budgets, wiring and
records) from what is on disk, without the network and without changing branches or other history.

It does not belong when it asks a remote, deletes or rewrites, or is housekeeping that a repository would want without
declaring a flow. Such a command is a program of its own. `landed` and `branches` are now `gitlanded`
(`crates/gitlanded`, not released), which depends on no `tierline` crate.

## Consequences

- Good: "works offline" holds for every command again, and a tool that runs in commit hooks cannot delete a branch.
- Bad: a second program to build and, once released, to publish and pin.
- `no-vendored` refuses a copied script only when a released program replaces it, so the copies of the two scripts are
  not refused.

## Confirmation

`scripts/quality/check-boundaries.sh` fails when `gitlanded` and the `tierline` crates depend on each other.

## Update 2026-12-30

`crates/gitlanded` is removed: its program is maintained outside this repository now. The decision stands, `tierline`
has neither command. The two recipes, `just git-cleanup` and `just q-landed`, run the small scripts again, so the
confirmation above no longer applies.
