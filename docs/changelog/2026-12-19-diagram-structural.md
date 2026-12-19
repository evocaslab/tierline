# claude/diagram-structural-review

- `check` (`diagram`) no longer calls the dev-flow model old after a workflow commit that leaves its structure alone:
  cache steps, `with:` options, `retention-days` and comments, besides version and SHA pins. Added or removed
  workflows, triggers, jobs, actions and commands still age it, and so does a changed `if:` or `continue-on-error:`.
