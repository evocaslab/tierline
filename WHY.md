# Why tierline exists

`tierline` checks a repository's development flow offline: the tiers from commit to pre-merge to periodic runs, their
time budgets, and the wiring across `dev-flow.toml`, `AGENTS.md`, `justfile`, `.pre-commit-config.yaml`, and CI
workflows. It also selects, shards, and runs tier hooks through `prek` or `pre-commit` under those budgets and records
tier passes as git notes. It is for maintainers and coding-agent workflows that keep a multi-tier gate in git and want
to know when a recipe is emptied, a hook is dropped, or a periodic tier stops running.

## When not to use it

- You only want to run linters, formatters, or tests at commit, push, or in CI: use [prek](https://prek.j178.dev/),
  [pre-commit](https://pre-commit.com/), and your CI workflows directly. `tierline` sits on top of them and does not
  lint or test your source code.
- A single required CI check on the main branch is enough and you have no local tiers or time budgets to keep aligned.
- You want general repository hygiene (file presence, naming, license checks, or workflow pinning) without a tiered
  flow model: use [alint](https://github.com/zeropier/alint).
- You already write organization-wide config policies in OPA Rego across Terraform, Kubernetes, and CI: use
  [Conftest](https://www.conftest.dev/).
- You want GitHub Actions syntax or security linting: use [actionlint](https://github.com/rhysd/actionlint) and
  [zizmor](https://github.com/zizmorcore/zizmor).
- You want supply-chain security scoring or continuous enforcement of GitHub repository settings across an organization:
  use [OpenSSF Scorecard](https://github.com/ossf/scorecard) or [OpenSSF Allstar](https://github.com/ossf/allstar).
- You keep repositories aligned with a shared Cookiecutter template: use [cruft](https://github.com/cruft/cruft).
- You do not want `dev-flow.toml`, `AGENTS.md`, and `justfile` conventions, or you need a stable 1.0 config format.

## Compared with

| Tool | What it does better | What it does not do of this job |
| --- | --- | --- |
| [alint](https://github.com/zeropier/alint) | General repository linting in Rust via `.alint.yml` with bundled rulesets, GitHub Actions SHA-pinning checks, `alint fix`, pre-commit hooks, and LSP editor support. | Does not model flow tiers, enforce per-tier time budgets, or verify wiring across `dev-flow.toml`, `AGENTS.md`, `just`, and hook configs. |
| [Repolinter](https://github.com/todogroup/repolinter) | Checks repository files and patterns with conditional axioms (`where` clauses) and automated fix actions. Archived (read-only). | Archived; checks file presence and content rules rather than semantic wiring across `just` recipes, hooks, workflows, and time budgets. |
| [Conftest](https://www.conftest.dev/) | Evaluates arbitrary structured configs (YAML, JSON, TOML, HCL, Dockerfiles) in Rego, unit-tests policies (`conftest verify`), and shares bundles over OCI registries (`conftest pull`). | Ships no built-in model of `dev-flow.toml`, `AGENTS.md`, `justfile` recipes, git hook wiring, or tier time budgets; every rule must be written in Rego. |
| [OpenSSF Scorecard](https://github.com/ossf/scorecard) | Scores repository security posture (0–10 per check) across branch protection, pinned dependencies, and token permissions, with SARIF output for GitHub Code Scanning. | Targets supply-chain security posture and GitHub settings rather than offline checks of local flow files, `just` recipes, hooks, or time budgets. |
| [OpenSSF Allstar](https://github.com/ossf/allstar) | Continuously monitors GitHub organizations from a `.allstar` repo and enforces security policies by logging, opening issues, or reverting settings via a GitHub Action or service. | Enforces GitHub-hosted repository settings online rather than checking local git-tracked flow wiring and tier budgets offline. |
| [cruft](https://github.com/cruft/cruft) | Detects drift against an upstream Cookiecutter template (`cruft check`) and merges template updates (`cruft update`). | Only compares against a template; does not inspect whether local edits emptied a gate recipe, broke hook wiring, or exceeded a tier budget. |
| [actionlint](https://github.com/rhysd/actionlint) | Static checker for `.github/workflows/` validating YAML, `${{ }}` expression types, action inputs/outputs, cron schedules, runner labels, and embedded scripts via ShellCheck and Pyflakes. | Only lints GitHub Actions workflow files; knows nothing about local commit hooks, `just` recipes, `AGENTS.md`, `dev-flow.toml`, or tier budgets. |

Checked on 2026-12-31.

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
