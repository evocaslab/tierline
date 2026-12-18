# Run locks across checkouts (feat/run-locks-checkouts)

## Changed

- A `[run.locks]` group now also holds between `run`s in different worktrees of one repo, of any tier: the second one
  waits and says who holds the lock. The wait is not counted against the limit or in the recorded seconds.

## Tests

A run in a second worktree waits for one that holds the lock, says so, and records its seconds without the wait.
