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
| T4 | periodic | `just q-nightly` daily by the `nightly` job of the `tierline` workflow; Dependabot opens update pull requests weekly |

The repo checks its own flow: the `dev-flow` hook (T0, and so T2) runs the published version that `dev-flow.toml`
pins, and the `ci` workflow runs that version and then the code under test. The `ci` workflow also pipes
`tierline check --format ommascore` (the code under test, with the required checks of `main`) and
`dossier check --format check-result` (the same commit as the `dossier` hook) into
[OmmaScore](https://github.com/evocaslab/ommascore)'s `strict@1` verdict. CI has no atlas binary, so the `diagram`
rule is `unknown` there.

The `tierline` workflow is written by `tierline ci` from `dev-flow.toml` (never by hand; `tierline ci --check` says
whether it is current), with the tools of the gate from `.github/actions/tierline-setup`. Its `landing` job runs T2 on
pushes to `main`, pull requests and dispatch. Its `nightly` job runs `just q-nightly`: the full gate, whose result it
records as tier `nightly` in the `refs/notes/tierline` notes and pushes. The release workflow runs `scripts/release/proof.sh`: `tierline proof
--records`, and a tag is refused unless `t2`, `t4`, `release`, `model`, `deferred` and `periodic` are `ok`. Its other
conditions are printed and not judged: `t0` is the hook of a developer's clone and `time` needs commit runs that are
only recorded there. Before a first release
(or after a failed night) start the nightly job with `gh workflow run tierline.yml` or wait for the schedule.

A release is a `v*` tag cut by `just release-cut` ([RELEASING](RELEASING.md)). A refusal at commit or landing is fixed
at its cause, never bypassed.
