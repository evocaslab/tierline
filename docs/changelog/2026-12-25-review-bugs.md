# claude/review-bugs-1

## Fixed

- `run` with `TIERLINE_HOOK_CACHE=1` runs a hook again after a change of a file mode or link target, `git add`, a
  commit, an amend or another branch.
- `run --fix` plans again after a `[fix]` command changed files, so hooks for the new files run.
- `run --stage manual` is never carried by the record of a gate pass.
- A narrowed Cargo hook includes the root package when it depends on a changed member.
- `proof`: a periodic pass that deferred a hook its tier covers no longer counts. A repo can now see `periodic` fail
  where it passed before.
- A zone's `requires-periodic` stays unproven when a failed record has no usable time, when a failure has the same
  time as a pass, or when a zone of that tier has no `max-age` anywhere.
- `time --wait-open`: an open text that is part of the done text no longer keeps the wait open for ever.
- `splitcheck`: the files of a crate in a one-letter folder are no longer given to the root package; `--record` finds a
  `[baseline]` header with a comment and refuses an indented table after it. More units can be reported than before.

## Tests

One failing case per fix, in the test files of the crates.
