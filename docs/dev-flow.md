# Development flow

Kind: tool. The tier commands and budgets are in [`dev-flow.toml`](../dev-flow.toml); the path is the model in
[architecture/dev-flow](architecture/dev-flow/atlas.yaml). Change them together with the hooks, recipes or workflows
they describe.

| Tier | When | What runs |
| --- | --- | --- |
| T0 | commit | the prek pre-commit hooks on the changed files |
| T1 | push | `just q-gate-bg` (advisory), plus the pre-push hooks |
| T2 | landing | `just q-check` on the branch merged with `origin/main`, and `just q-integrity` |
| T3 | after the merge | none beyond the `ci` workflow |
| T4 | periodic | none; Dependabot opens update pull requests weekly |

A release is a `v*` tag cut by `just release-cut` ([RELEASING](RELEASING.md)). A refusal at commit or landing is fixed
at its cause, never bypassed.
