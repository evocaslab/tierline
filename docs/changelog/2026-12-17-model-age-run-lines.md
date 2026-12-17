# claude/fill-261217-model-age-ignores-version-moves-in-run-lines

- `check` (`diagram`) no longer calls the dev-flow model old after a commit that only moves a `name==X.Y.Z` pin inside
  a workflow `run:` command (`pipx run --spec`, `uvx --from`, `pip install`).
