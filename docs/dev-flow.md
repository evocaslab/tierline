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

The repo checks its own flow: the `dev-flow` hook (T0, and so T2) runs the published version that `dev-flow.toml`
pins, and the `ci` workflow runs that version and then the code under test. The `ci` workflow also pipes
`tierline check --format ommascore` (the code under test, with the required checks of `main`) and
`dossier check --format check-result` (the same commit as the `dossier` hook) into
[OmmaScore](https://github.com/evocaslab/ommascore)'s `strict@1` verdict. CI has no atlas binary, so the `diagram`
rule is `unknown` there.

A release is a `v*` tag cut by `just release-cut` ([RELEASING](RELEASING.md)). A refusal at commit or landing is fixed
at its cause, never bypassed.
