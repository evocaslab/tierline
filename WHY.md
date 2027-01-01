# Why tierline exists

`tierline` checks a repository's development flow offline: the tiers from commit to pre-merge to periodic runs, their
time budgets, and the wiring across `dev-flow.toml`, `AGENTS.md`, `justfile`, `.pre-commit-config.yaml`, and CI
workflows. It also selects, shards, and runs tier hooks through `prek` or `pre-commit` under those budgets and records
tier passes as git notes. It is for maintainers and coding-agent workflows that keep a multi-tier gate in git and want
to know when a recipe is emptied, a hook is dropped, or a periodic tier stops running.

## When not to use it

- You only want to run linters, formatters, or tests at commit, push, or in CI: use [prek](https://prek.j178.dev/),
  [pre-commit](https://pre-commit.com/), and your CI workflows directly. `tierline` sits on top of them and does not
  run or write your checks of the source code: it checks that they are still wired as you said.
- A single required CI check on the main branch is enough: one workflow, no local tiers or time budgets to keep
  aligned, nobody who is likely to empty it unnoticed.
- You want general repository hygiene (file presence, naming, license checks, or workflow pinning) without a tiered
  flow model: use [alint](https://github.com/zeropier/alint).
- You already write organization-wide config policies in OPA Rego across Terraform, Kubernetes, and CI: use
  [Conftest](https://www.conftest.dev/).
- You want GitHub Actions syntax or security linting: use [actionlint](https://github.com/rhysd/actionlint) and
  [zizmor](https://github.com/zizmorcore/zizmor).
- You want supply-chain security scoring or continuous enforcement of GitHub repository settings across an organization:
  use [OpenSSF Scorecard](https://github.com/ossf/scorecard) or [OpenSSF Allstar](https://github.com/ossf/allstar).
- You keep repositories aligned with a shared Cookiecutter template: use [cruft](https://github.com/cruft/cruft).
- You do not want its conventions: `AGENTS.md` and `dev-flow.toml` naming the kind of repository and the tiers, and a
  `justfile`. `init --profile standard` writes less, and single rules can be skipped with a reason
  ([setup and rules](docs/reference/setup.md)).
- You need a stable format: before 1.0 a minor release can change the command line or the config.

## Compared with

Checked on 2026-12-31.

| Tool | What it does better | What it does not do of this job | Pick it instead when |
| --- | --- | --- | --- |
| [alint](https://github.com/zeropier/alint) | General repository linting from `.alint.yml`, with bundled rulesets, GitHub Actions pinning checks, `alint fix`, a pre-commit hook and editor support. | Its README describes no flow tiers or per-tier time budgets. | you want rules about files and their contents |
| [Repolinter](https://github.com/todogroup/repolinter) | Rulesets over files and their contents, with conditions (`axioms`) and fix actions. | Archived; no model of tiers or time budgets. | you already maintain its rulesets |
| [Conftest](https://www.conftest.dev/) | Policies in Rego over YAML, JSON, TOML, HCL and more, with policy tests (`conftest verify`) and bundles in OCI registries. | No built-in model of the flow; every rule is yours to write in Rego. | you want your own policies over many kinds of configuration |
| [OpenSSF Scorecard](https://github.com/ossf/scorecard) | Scores a project's security practices per check, such as branch protection, pinned dependencies and token permissions. | Rates security practices, not whether your commit and merge checks are still wired. | you want a security rating of a repository |
| [OpenSSF Allstar](https://github.com/ossf/allstar) | Watches GitHub organizations for policy violations, opens issues and can revert settings; you run it yourself as an Action or a service. | Enforces repository settings on GitHub, not local flow files or time budgets. | the problem is settings drifting across a GitHub organization |
| [cruft](https://github.com/cruft/cruft) | Tells you when a project is behind its Cookiecutter template (`cruft check`) and applies updates (`cruft update`). | Compares with a template only. | your repositories should follow one template |
| [actionlint](https://github.com/rhysd/actionlint) | Static checks of workflow files: syntax, `${{ }}` types, action inputs, cron, runner labels, scripts through ShellCheck and Pyflakes. | Reads workflow files only. | the risk is a broken workflow file |

## What stays out

- **Code and workflow linting:** Source linters, type checkers, [actionlint](https://github.com/rhysd/actionlint), and
  [zizmor](https://github.com/zizmorcore/zizmor) belong inside the hooks a tier runs, not reimplemented in `tierline`.
- **General repository hygiene:** Checking standard files, naming rules, or metadata belongs in a repository linter such
  as [alint](https://github.com/zeropier/alint).
- **Generic policy engines:** Arbitrary Rego checks over infrastructure or application manifests belong in
  [Conftest](https://www.conftest.dev/).
- **Live GitHub API audits and org bots:** Querying remote branch protection or auto-remediating org settings conflicts
  with `tierline`'s offline, local-files design; combine with [OpenSSF Scorecard](https://github.com/ossf/scorecard) or
  [OpenSSF Allstar](https://github.com/ossf/allstar).
- **Template scaffolding and syncing:** Keeping project boilerplate in sync with a Cookiecutter template belongs in
  [cruft](https://github.com/cruft/cruft).

## Sources

- [alint](https://github.com/zeropier/alint) ([alint.org](https://alint.org/))
- [Repolinter](https://github.com/todogroup/repolinter)
- [Conftest](https://www.conftest.dev/) ([GitHub](https://github.com/open-policy-agent/conftest))
- [OpenSSF Scorecard](https://github.com/ossf/scorecard) ([scorecard.dev](https://scorecard.dev/))
- [OpenSSF Allstar](https://github.com/ossf/allstar)
- [cruft](https://github.com/cruft/cruft)
- [actionlint](https://github.com/rhysd/actionlint)
- [zizmor](https://github.com/zizmorcore/zizmor)
- [prek](https://prek.j178.dev/)
- [pre-commit](https://pre-commit.com/)
