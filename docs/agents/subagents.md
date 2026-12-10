# Subagents

The binding short version.

## Brief footer for agents that implement or land work

- Run the gate in the foreground (or wait for it in the foreground); leave no background task at hand-back, and never
  hand back while a child task runs.
- Edit with the editor tools, not `sed -i` or `perl -pi` on tracked files.
- End the final report with a block the delegator can check: branch, final commit, gate result, whether it landed.
- The delegator checks it with `just q-landed <commit>` before telling anyone it is done; a report is a claim, not proof.
