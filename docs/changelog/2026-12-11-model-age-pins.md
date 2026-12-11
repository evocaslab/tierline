# fix/model-age-pins

- `check` (`diagram`) no longer calls the dev-flow model old after a commit that only moves versions or SHA pins
  (`uses:` refs and their version comments, hook `rev`, versions in `additional_dependencies`).
- A staged change of the model counts as current, so the commit that changes the flow can carry it.
- Release 0.2.1.
