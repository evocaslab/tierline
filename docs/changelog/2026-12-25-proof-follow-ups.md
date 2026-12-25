# claude/proof-follow-ups

## Changed

- A zone's `requires-periodic` counts no hook the run deferred, and none of a run without a `deferred` list.
- `proof`: with per-hook results in a record, a periodic pass needs a `pass` of every hook in `covers`. A repo can now
  see `periodic` fail where it passed before.
- The message for an undated failure names its commit; "has no pass" names the hooks that were left out.
- The hook cache key holds content, index and commit, not other refs: a hook that reads another branch, a tag or a
  remote can be skipped after that ref moved.

## Tests

One case for each of the first two points.
