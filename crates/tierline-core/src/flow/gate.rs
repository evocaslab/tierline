//! `[gate]` of `dev-flow.toml`: declarative path-scoped gate profiles.

use std::collections::BTreeSet;

use regex::Regex;
use toml::{Table, Value};

use super::{FlowError, invalid, table, text};

const GATE_KEYS: [&str; 1] = ["scopes"];
const SCOPE_KEYS: [&str; 3] = ["name", "paths", "command"];

/// `[gate]` in `dev-flow.toml`: declarative path-scoped gate profiles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gate {
    /// `[[gate.scopes]]` entries in declaration order (narrowest first).
    pub scopes: Vec<GateScope>,
}

/// One `[[gate.scopes]]` entry in `dev-flow.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateScope {
    /// Scope name (e.g. `"docs"`, `"scripts"`). Never `"full"`.
    pub name: String,
    /// Glob patterns of paths covered by this scope (e.g. `["README.md", "docs/**"]`).
    pub paths: Vec<String>,
    /// Command line to run when this scope is selected (e.g. `"just q-docs"`).
    pub command: String,
}

/// Compile a path glob pattern into an anchored regular expression.
///
/// Supports `*` (single path segment), `**` (zero or more segments), `?` (single non-`/` character),
/// and `[...]` character classes.
pub(crate) fn glob_to_regex(pattern: &str) -> Result<Regex, String> {
    if pattern.is_empty() || pattern.contains('\0') {
        return Err("glob pattern must not be empty or contain NUL".to_owned());
    }
    let normalized = pattern.strip_prefix("./").unwrap_or(pattern);
    let mut regex = String::from("^");
    let mut chars = normalized.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '*' => {
                if chars.peek() == Some(&'*') {
                    chars.next();
                    if chars.peek() == Some(&'/') {
                        chars.next();
                        regex.push_str("(?:.*/)?");
                    } else {
                        regex.push_str(".*");
                    }
                } else {
                    regex.push_str("[^/]*");
                }
            }
            '?' => regex.push_str("[^/]"),
            '[' => {
                regex.push('[');
                let mut closed = false;
                let mut first = true;
                for inner in chars.by_ref() {
                    if first && inner == '!' {
                        regex.push('^');
                        first = false;
                        continue;
                    }
                    first = false;
                    if inner == ']' {
                        regex.push(']');
                        closed = true;
                        break;
                    }
                    if inner == '\\' {
                        regex.push_str("\\\\");
                    } else {
                        regex.push(inner);
                    }
                }
                if !closed {
                    return Err(format!("unclosed character class in glob: {pattern}"));
                }
            }
            '.' | '+' | '(' | ')' | '{' | '}' | '^' | '$' | '|' | '\\' => {
                regex.push('\\');
                regex.push(ch);
            }
            other => regex.push(other),
        }
    }
    regex.push('$');
    Regex::new(&regex).map_err(|error| format!("invalid glob `{pattern}`: {error}"))
}

pub(super) fn gate(value: &Value) -> Result<Gate, FlowError> {
    let row = table(value, "gate", &GATE_KEYS)?;
    let Some(scopes_val) = row.get("scopes") else {
        return Ok(Gate::default());
    };
    let Value::Array(rows) = scopes_val else {
        return invalid("gate.scopes must be an array of tables ([[gate.scopes]])");
    };
    let mut scopes = Vec::with_capacity(rows.len());
    let mut seen_names = BTreeSet::new();
    for (index, item) in (1_usize..).zip(rows) {
        let label = format!("gate.scopes {index}");
        let scope_table = table(item, &label, &SCOPE_KEYS)?;
        let scope = parse_scope(scope_table, &label, &mut seen_names)?;
        scopes.push(scope);
    }
    Ok(Gate { scopes })
}

fn parse_scope(
    row: &Table,
    label: &str,
    seen_names: &mut BTreeSet<String>,
) -> Result<GateScope, FlowError> {
    let Some(name_val) = row.get("name") else {
        return invalid(format!("{label}: name is required"));
    };
    text(name_val, &format!("{label}.name"))?;
    let name = name_val.as_str().unwrap_or_default().to_owned();
    if name == "full" {
        return invalid(format!(
            "{label}.name: `full` is reserved for the fallback gate"
        ));
    }
    if !seen_names.insert(name.clone()) {
        return invalid(format!("{label}: duplicate scope name `{name}`"));
    }

    let Some(cmd_val) = row.get("command") else {
        return invalid(format!("{label} ({name}): command is required"));
    };
    text(cmd_val, &format!("{label} ({name}).command"))?;
    let command = cmd_val.as_str().unwrap_or_default().to_owned();

    let Some(paths_val) = row.get("paths") else {
        return invalid(format!("{label} ({name}): paths is required"));
    };
    let Value::Array(path_rows) = paths_val else {
        return invalid(format!("{label} ({name}).paths must be a list of globs"));
    };
    if path_rows.is_empty() {
        return invalid(format!(
            "{label} ({name}).paths must name at least one glob pattern"
        ));
    }
    let mut paths = Vec::with_capacity(path_rows.len());
    for (idx, item) in (1_usize..).zip(path_rows) {
        text(item, &format!("{label} ({name}).paths {idx}"))?;
        let pat = item.as_str().unwrap_or_default();
        if let Err(why) = glob_to_regex(pat) {
            return invalid(format!("{label} ({name}).paths {idx}: {why}"));
        }
        paths.push(pat.to_owned());
    }
    Ok(GateScope {
        name,
        paths,
        command,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::{FlowError, parse};

    #[test]
    fn parses_valid_gate_scopes() {
        let file = parse(
            "kind = \"tool\"\n\
             [[gate.scopes]]\n\
             name = \"docs\"\n\
             paths = [\"README.md\", \"docs/**\"]\n\
             command = \"just q-docs\"\n",
        )
        .unwrap();
        assert_eq!(file.gate.scopes.len(), 1);
        assert_eq!(file.gate.scopes[0].name, "docs");
        assert_eq!(file.gate.scopes[0].paths, ["README.md", "docs/**"]);
        assert_eq!(file.gate.scopes[0].command, "just q-docs");
    }

    #[test]
    fn refuses_invalid_gate_scopes() {
        let cases = [
            ("gate = 1", "gate must be a table"),
            ("[gate]\nother = 1", "gate has unknown keys: other"),
            (
                "[gate]\nscopes = 1",
                "gate.scopes must be an array of tables",
            ),
            (
                "[[gate.scopes]]\nother = 1",
                "gate.scopes 1 has unknown keys: other",
            ),
            ("[[gate.scopes]]", "gate.scopes 1: name is required"),
            (
                "[[gate.scopes]]\nname = \"full\"\npaths = [\"docs/**\"]\ncommand = \"just q\"",
                "gate.scopes 1.name: `full` is reserved",
            ),
            (
                "[[gate.scopes]]\nname = \"docs\"",
                "gate.scopes 1 (docs): command is required",
            ),
            (
                "[[gate.scopes]]\nname = \"docs\"\ncommand = \"just q-docs\"",
                "gate.scopes 1 (docs): paths is required",
            ),
            (
                "[[gate.scopes]]\nname = \"docs\"\ncommand = \"just q-docs\"\npaths = []",
                "gate.scopes 1 (docs).paths must name at least one glob pattern",
            ),
            (
                "[[gate.scopes]]\nname = \"docs\"\ncommand = \"just q-docs\"\npaths = [\"[unclosed\"]",
                "unclosed character class in glob",
            ),
            (
                "[[gate.scopes]]\nname = \"docs\"\ncommand = \"just q-docs\"\npaths = [\"docs/**\"]\n\
                 [[gate.scopes]]\nname = \"docs\"\ncommand = \"just q-docs\"\npaths = [\"README.md\"]",
                "duplicate scope name `docs`",
            ),
        ];
        for (content, expected) in cases {
            let got = parse(&format!("kind = \"tool\"\n{content}"));
            match got {
                Err(FlowError::Invalid(msg)) => {
                    assert!(msg.contains(expected), "{content}: {msg}");
                }
                other => panic!("{content}: expected Invalid({expected}), got {other:?}"),
            }
        }
    }

    #[test]
    fn glob_matching_handles_wildcards() {
        let docs = glob_to_regex("docs/**").unwrap();
        assert!(docs.is_match("docs/a.md"));
        assert!(docs.is_match("docs/sub/b.md"));
        assert!(!docs.is_match("docs2/a.md"));

        let any_md = glob_to_regex("**/*.md").unwrap();
        assert!(any_md.is_match("README.md"));
        assert!(any_md.is_match("docs/a.md"));
        assert!(any_md.is_match("docs/sub/b.md"));
        assert!(!any_md.is_match("src/lib.rs"));

        let single = glob_to_regex("scripts/*.sh").unwrap();
        assert!(single.is_match("scripts/check.sh"));
        assert!(!single.is_match("scripts/sub/check.sh"));
    }
}
