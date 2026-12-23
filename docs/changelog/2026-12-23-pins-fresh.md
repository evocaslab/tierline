# claude/pub-1

## What changed

- `tierline check --latest X.Y.Z`: the new `pins-fresh` rule fails a pin of tierline that is behind that release
  (`behind: major|minor|patch`), in `dev-flow.toml`, the hook config and the workflows. You look the version up, so the
  check stays offline. Without `--latest` the rule is `n.a.`; `--skip` and `[check] skip` accept its name.
- Breaking for the Rust API of `evocaslab-tierline-core`: `check::Options` has a new field `latest`, and `check::RULES`
  has nine names.

Closes [#50](https://github.com/evocaslab/tierline/issues/50).
