# gitlanded

Say whether work landed on `origin`'s default branch, and remove the merged agent branches. Not released; the name is a
working name.

```bash
gitlanded landed COMMIT_OR_BRANCH... [--dir DIR] [--no-fetch]   # did each land, is the primary checkout level
gitlanded branches [DIR] [--delete] [--no-fetch]               # merged feat/ fix/ chore/ docs/ branches; a dry run
```

Exit 0: all is well. Exit 1: `landed` found something that did not land or a primary checkout that is not level and
clean, or `branches --delete` could not delete a branch. Exit 2: wrong usage, or `git` could not be asked, which is
never a pass.

Both reach the network: they run `git ls-remote`, `git fetch` (and `git push` for `branches --delete`) against
`origin`; `--no-fetch` judges by what the clone has (never with `--delete`). `git` signs in as you do (`GIT_SSH`,
`GIT_SSH_COMMAND`, `GIT_SSH_VARIANT`, `GIT_ASKPASS`) and never waits at a prompt of its own. The other `GIT_*`
variables, identity ones aside, are not passed on. A call over 600 s, or over `GITLANDED_TOOL_TIMEOUT` seconds, is
stopped.

`branches` keeps every branch that is unmerged (squash-merged ones included), checked out, rebased or bisected in a
worktree (one whose folder is away included), the default branch of `origin`, or at its tip with no commits of its own.
It deletes a branch only while it is still at the commit judged, and never lets `git` prune a worktree record.

Limit: an empty branch is kept only while it is at the default branch's tip. After any other landing it counts as
merged, so `branches --delete` deletes it. No commit is lost; create the branch again.
