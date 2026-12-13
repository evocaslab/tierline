# Development flow

Kind: @KIND@. The tier commands are in [`dev-flow.toml`](../dev-flow.toml); the path is the model in
[architecture/dev-flow](architecture/dev-flow/atlas.yaml). Change them together with the hooks, recipes or workflows
they describe.

| Tier | When | What runs |
| --- | --- | --- |
| T0 | commit | the pre-commit hooks |
| T1 | push | none |
| T2 | landing | `just q-check` on the branch merged with the main branch |
| T3 | after the merge | none |
| T4 | periodic | none |
