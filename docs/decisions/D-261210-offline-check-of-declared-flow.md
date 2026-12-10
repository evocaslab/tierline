---
id: D-261210-offline-check-of-declared-flow
status: accepted
date: 2026-12-10
reopen_when: a rule cannot be judged without data from a server, and the caller cannot fetch it
---

# The check works offline on what the repository declares

## Context

A repository's gates live in several places: `dev-flow.toml`, just recipes, git hooks and CI workflows. A check of
them runs in a commit hook, where it must be fast, give the same answer on every machine and need no credential.

## Drivers

- The same result in a hook, in CI and on a laptop without a network.
- No token or account in a tool that runs on every commit.

## Considered options

| Option | Fits the drivers | Cost | Hard to undo | Evidence |
| --- | --- | --- | --- | --- |
| **Offline, remote data passed in as a file** (chosen) | yes | the caller fetches required checks | no | `check --required-file` |
| Ask the hosting API from the tool | no: needs a token and a network | HTTP client, auth, rate limits | yes, once users rely on it | none |

## Decision

In the context of a check that runs on every commit, facing rules that sometimes need server data, we chose to read only
the checkout and to take remote data as a file over calling an API, to achieve a fast and repeatable result without
credentials, accepting that a caller has to fetch that file.

## Consequences

- Good: no HTTP client is a dependency; nothing to leak.
- Bad: a rule about server settings is only as fresh as the file the caller passes.

## Confirmation

`crates/tierline/tests/check.rs` runs every rule on local fixtures; `deny.toml` and the manifests hold no HTTP client.

## Sources

- `crates/tierline/tests/check.rs`, read 2026-12-10
- `ARCHITECTURE.md`, section Invariants, read 2026-12-10
