//! Path-scoped gate planner: select the narrowest safe gate scope(s) for a diff.
//!
//! Fail-closed: missing `[[gate.scopes]]`, protected config/lockfile/workflow paths, or any path
//! not matched by a declared scope always select `"full"`.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::flow::{GateScope, glob_to_regex};
use crate::pattern::{Pattern, compile};

/// Paths that always require the full gate, regardless of `[[gate.scopes]]`:
/// hook configs, `dev-flow.toml`, `.gitmodules`, and lockfiles anywhere in the repo.
static PROTECTED_ANYWHERE: Pattern = Pattern::new(|| {
    compile(
        r"(^|/)(\.pre-commit-config\.ya?ml|\.pre-commit-hooks\.yaml|prek\.toml|dev-flow\.toml|\.gitmodules|Cargo\.lock|uv\.lock|poetry\.lock|pdm\.lock|Pipfile\.lock|pixi\.lock|conda-lock\.yml|package-lock\.json|npm-shrinkwrap\.json|pnpm-lock\.yaml|yarn\.lock|bun\.lockb?|deno\.lock|Gemfile\.lock|composer\.lock|go\.sum|flake\.lock|Podfile\.lock|pubspec\.lock|gradle\.lockfile|\.terraform\.lock\.hcl)$",
    )
});

/// Root-level build, gate, and lint configuration files that always require the full gate.
static PROTECTED_ROOT: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"^(?:justfile|Justfile|\.justfile|Cargo\.toml|pyproject\.toml|package\.json|deny\.toml|rust-toolchain\.toml|clippy\.toml|\.clippy\.toml|rustfmt\.toml|\.markdownlint(?:-cli2)?\.(?:json|jsonc|ya?ml)|\.markdownlintrc)$",
    )
});

/// What a gate plan is computed from.
#[derive(Debug)]
pub struct Request<'a> {
    /// Declared `[[gate.scopes]]` entries from `dev-flow.toml`, in declaration order.
    pub scopes: &'a [GateScope],
    /// The full-gate command (`[tiers] T2`), if declared.
    pub full_command: Option<&'a str>,
    /// Changed paths from `git diff --name-only <base>...HEAD`.
    pub changed_paths: &'a [String],
}

/// Whether narrow scope(s) or the full gate is required.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Every changed path is covered by declared `[[gate.scopes]]`.
    Scoped,
    /// Fallback to the full gate.
    #[default]
    Full,
}

/// One selected gate scope and the changed paths that triggered it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectedScope {
    /// Scope name from `[[gate.scopes]]`.
    pub name: String,
    /// Command line for this scope.
    pub command: String,
    /// Changed paths that matched this scope.
    pub paths: Vec<String>,
}

/// Why a changed path selected its scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PathExplanation {
    /// Changed path relative to the repo root.
    pub path: String,
    /// Selected scope name, or `"full"`.
    pub scope: String,
    /// Human-readable reason for the selection.
    pub why: String,
}

/// The computed gate plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Plan {
    /// `scoped` or `full`.
    pub mode: Mode,
    /// Single selected scope name, `"full"`, or `None` when zero or multiple scopes were selected.
    pub scope: Option<String>,
    /// Why `"full"` was selected; `None` when `scoped`.
    pub reason: Option<String>,
    /// Selected narrow scopes in declaration order (empty when `full` or no changes).
    pub scopes: Vec<SelectedScope>,
    /// Commands to run in order.
    pub commands: Vec<String>,
    /// Per-path explanation in input order.
    pub explanations: Vec<PathExplanation>,
}

/// Return a reason if `path` must always trigger the full gate.
fn protected_reason(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\u{fffd}') {
        return Some(format!("unreadable or non-UTF-8 path: {path}"));
    }
    let normalized = path.strip_prefix("./").unwrap_or(path);
    if normalized.starts_with(".github/workflows/") || normalized == ".github/workflows" {
        return Some(format!("workflow path: {normalized}"));
    }
    if normalized.starts_with(".cargo/")
        || PROTECTED_ANYWHERE.is_match(normalized)
        || PROTECTED_ROOT.is_match(normalized)
    {
        return Some(format!("protected config/lockfile: {normalized}"));
    }
    None
}

fn full_commands(full_command: Option<&str>) -> Vec<String> {
    full_command.map_or_else(Vec::new, |cmd| vec![cmd.to_owned()])
}

fn full_plan(
    reason: String,
    full_command: Option<&str>,
    explanations: Vec<PathExplanation>,
) -> Plan {
    Plan {
        mode: Mode::Full,
        scope: Some("full".to_owned()),
        reason: Some(reason),
        scopes: Vec::new(),
        commands: full_commands(full_command),
        explanations,
    }
}

/// Compute the narrowest safe gate plan for `request`.
#[must_use]
pub fn plan(request: &Request<'_>) -> Plan {
    if request.scopes.is_empty() {
        let reason = "no [[gate.scopes]] declared in dev-flow.toml".to_owned();
        let explanations = request
            .changed_paths
            .iter()
            .map(|path| PathExplanation {
                path: path.clone(),
                scope: "full".to_owned(),
                why: reason.clone(),
            })
            .collect();
        return full_plan(reason, request.full_command, explanations);
    }

    let compiled: Vec<(&GateScope, Vec<(&str, Regex)>)> = request
        .scopes
        .iter()
        .map(|scope| {
            let matchers = scope
                .paths
                .iter()
                .filter_map(|pat| glob_to_regex(pat).ok().map(|re| (pat.as_str(), re)))
                .collect();
            (scope, matchers)
        })
        .collect();

    let mut scope_paths: Vec<Vec<String>> = vec![Vec::new(); compiled.len()];
    let mut explanations = Vec::with_capacity(request.changed_paths.len());
    let mut full_reason: Option<String> = None;

    for path in request.changed_paths {
        if let Some(why) = protected_reason(path) {
            full_reason.get_or_insert_with(|| why.clone());
            explanations.push(PathExplanation {
                path: path.clone(),
                scope: "full".to_owned(),
                why,
            });
            continue;
        }
        let normalized = path.strip_prefix("./").unwrap_or(path);
        let matched = compiled
            .iter()
            .enumerate()
            .find_map(|(idx, (scope, matchers))| {
                matchers
                    .iter()
                    .find(|(_, re)| re.is_match(normalized))
                    .map(|(pat, _)| (idx, scope, *pat))
            });
        if let Some((idx, scope, pat)) = matched {
            scope_paths[idx].push(path.clone());
            explanations.push(PathExplanation {
                path: path.clone(),
                scope: scope.name.clone(),
                why: format!("matched `{pat}` in scope `{}`", scope.name),
            });
        } else {
            full_reason.get_or_insert_with(|| format!("unmatched path: {path}"));
            explanations.push(PathExplanation {
                path: path.clone(),
                scope: "full".to_owned(),
                why: "no matching scope in [[gate.scopes]]".to_owned(),
            });
        }
    }

    if let Some(reason) = full_reason {
        return full_plan(reason, request.full_command, explanations);
    }

    let mut scopes = Vec::new();
    let mut commands = Vec::new();
    for ((scope, _), paths) in compiled.into_iter().zip(scope_paths) {
        if paths.is_empty() {
            continue;
        }
        if !commands.contains(&scope.command) {
            commands.push(scope.command.clone());
        }
        scopes.push(SelectedScope {
            name: scope.name.clone(),
            command: scope.command.clone(),
            paths,
        });
    }

    let single_scope = (scopes.len() == 1).then(|| scopes[0].name.clone());
    Plan {
        mode: Mode::Scoped,
        scope: single_scope,
        reason: None,
        scopes,
        commands,
        explanations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_scopes() -> Vec<GateScope> {
        vec![
            GateScope {
                name: "docs".to_owned(),
                paths: vec!["README.md".to_owned(), "docs/**".to_owned()],
                command: "just q-docs".to_owned(),
            },
            GateScope {
                name: "scripts".to_owned(),
                paths: vec!["scripts/**".to_owned()],
                command: "just q-scripts".to_owned(),
            },
            GateScope {
                name: "crate-core".to_owned(),
                paths: vec!["crates/tierline-core/**".to_owned()],
                command: "just q-core".to_owned(),
            },
        ]
    }

    fn paths(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn missing_scopes_always_selects_full() {
        let changed = paths(&["README.md"]);
        let out = plan(&Request {
            scopes: &[],
            full_command: Some("just q-check"),
            changed_paths: &changed,
        });
        assert_eq!(out.mode, Mode::Full);
        assert_eq!(out.scope.as_deref(), Some("full"));
        assert_eq!(out.commands, ["just q-check"]);
        assert!(
            out.reason
                .as_deref()
                .is_some_and(|r| r.contains("no [[gate.scopes]]"))
        );
    }

    #[test]
    fn docs_only_selects_docs_scope() {
        let scopes = sample_scopes();
        let changed = paths(&["README.md", "docs/dev-flow.md"]);
        let out = plan(&Request {
            scopes: &scopes,
            full_command: Some("just q-check"),
            changed_paths: &changed,
        });
        assert_eq!(out.mode, Mode::Scoped);
        assert_eq!(out.scope.as_deref(), Some("docs"));
        assert_eq!(out.reason, None);
        assert_eq!(out.commands, ["just q-docs"]);
        assert_eq!(out.scopes.len(), 1);
        assert_eq!(out.explanations.len(), 2);
        assert_eq!(out.explanations[0].scope, "docs");
        assert_eq!(out.explanations[1].scope, "docs");
    }

    #[test]
    fn single_crate_selects_crate_scope_even_with_crate_manifest() {
        let scopes = sample_scopes();
        let changed = paths(&[
            "crates/tierline-core/Cargo.toml",
            "crates/tierline-core/src/lib.rs",
        ]);
        let out = plan(&Request {
            scopes: &scopes,
            full_command: Some("just q-check"),
            changed_paths: &changed,
        });
        assert_eq!(out.mode, Mode::Scoped);
        assert_eq!(out.scope.as_deref(), Some("crate-core"));
        assert_eq!(out.commands, ["just q-core"]);
    }

    #[test]
    fn mixed_narrow_scopes_selects_both_in_order() {
        let scopes = sample_scopes();
        let changed = paths(&["scripts/check.sh", "docs/guide.md"]);
        let out = plan(&Request {
            scopes: &scopes,
            full_command: Some("just q-check"),
            changed_paths: &changed,
        });
        assert_eq!(out.mode, Mode::Scoped);
        assert_eq!(out.scope, None);
        assert_eq!(out.commands, ["just q-docs", "just q-scripts"]);
        assert_eq!(out.scopes.len(), 2);
    }

    #[test]
    fn unknown_path_fails_closed_to_full() {
        let scopes = sample_scopes();
        let changed = paths(&["README.md", "crates/tierline/src/main.rs"]);
        let out = plan(&Request {
            scopes: &scopes,
            full_command: Some("just q-check"),
            changed_paths: &changed,
        });
        assert_eq!(out.mode, Mode::Full);
        assert_eq!(out.scope.as_deref(), Some("full"));
        assert_eq!(out.commands, ["just q-check"]);
        assert_eq!(
            out.reason.as_deref(),
            Some("unmatched path: crates/tierline/src/main.rs")
        );
        assert_eq!(out.explanations[0].scope, "docs");
        assert_eq!(out.explanations[1].scope, "full");
    }

    #[test]
    fn protected_paths_fail_closed_even_if_glob_matches() {
        let scopes = vec![GateScope {
            name: "everything".to_owned(),
            paths: vec!["**".to_owned()],
            command: "just q-fast".to_owned(),
        }];
        for protected in [
            "Cargo.lock",
            "dev-flow.toml",
            ".pre-commit-config.yaml",
            ".github/workflows/ci.yml",
            "Cargo.toml",
            "justfile",
        ] {
            let changed = paths(&[protected]);
            let out = plan(&Request {
                scopes: &scopes,
                full_command: Some("just q-check"),
                changed_paths: &changed,
            });
            assert_eq!(out.mode, Mode::Full, "{protected}");
            assert_eq!(out.scope.as_deref(), Some("full"), "{protected}");
            assert_eq!(out.commands, ["just q-check"], "{protected}");
        }
    }

    #[test]
    fn empty_diff_with_scopes_runs_nothing() {
        let scopes = sample_scopes();
        let out = plan(&Request {
            scopes: &scopes,
            full_command: Some("just q-check"),
            changed_paths: &[],
        });
        assert_eq!(out.mode, Mode::Scoped);
        assert_eq!(out.scope, None);
        assert_eq!(out.scopes, Vec::new());
        assert_eq!(out.commands, Vec::<String>::new());
        assert_eq!(out.explanations, Vec::new());
    }

    #[test]
    fn empty_diff_without_scopes_selects_full() {
        let out = plan(&Request {
            scopes: &[],
            full_command: Some("just q-check"),
            changed_paths: &[],
        });
        assert_eq!(out.mode, Mode::Full);
        assert_eq!(out.scope.as_deref(), Some("full"));
        assert_eq!(out.scopes, Vec::new());
        assert_eq!(out.commands, ["just q-check"]);
        assert_eq!(out.explanations, Vec::new());
    }
}
