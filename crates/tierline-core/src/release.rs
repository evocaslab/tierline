//! The released version a repository declares: the part with id `release` of `versions.yaml` (format `versions/0`).
//!
//! The whole declaration is checked, so that a file one reader refuses is not half-read by another. A part's source is
//! a file with a dotted `key` or a `pattern` of one group, or a folder whose newest file names the version.

use std::collections::HashSet;

use regex::{Regex, RegexBuilder};
use thiserror::Error;
use yaml_rust2::Yaml;

use crate::yaml;

/// The declaration's path in a repository's root.
pub const DECLARATION: &str = "versions.yaml";
const FORMAT: &str = "versions/0";
const PART: &str = "release";
const KINDS: [&str; 5] = ["app", "contract", "image", "package", "schema"];
const SCHEMES: [&str; 4] = ["counter", "date", "digest", "semver"];

/// Why the released version cannot be read.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("{0}")]
pub struct Unreadable(String);

fn unreadable(message: impl Into<String>) -> Unreadable {
    Unreadable(message.into())
}

/// What of a folder's newest file is the version.
#[derive(Debug, Clone, Copy)]
pub enum Head {
    /// The number its name starts with.
    Number,
    /// The whole name.
    Name,
}

/// Where a part's version is read.
#[derive(Debug)]
pub enum Source {
    /// The value at a dotted key of a TOML, JSON or YAML file.
    Key {
        /// The file's path from the repository's root.
        file: String,
        /// The dotted key.
        key: String,
    },
    /// The group of a multi-line pattern in a file.
    Pattern {
        /// The file's path from the repository's root.
        file: String,
        /// The pattern, with one group.
        pattern: Regex,
    },
    /// The newest (last in name order) of a folder's files that match a glob.
    Folder {
        /// The folder's path from the repository's root.
        dir: String,
        /// The glob as written, for messages.
        glob: String,
        /// The glob, compiled.
        files: Regex,
        /// What of the newest name is the version.
        head: Head,
    },
}

/// A string field that must be there and not empty.
fn required(entry: &Yaml, name: &str, place: &str) -> Result<String, Unreadable> {
    match yaml::get(entry, name) {
        Some(Yaml::String(value)) if !value.is_empty() => Ok(value.clone()),
        _ => Err(unreadable(format!(
            "{place}: `{name}` must be a non-empty string"
        ))),
    }
}

/// A shell glob as `fnmatch` reads it: `*`, `?`, `[set]` and `[!set]`, all other characters themselves.
fn glob(pattern: &str) -> Option<Regex> {
    let mut out = String::from("(?s)^");
    let mut rest = pattern.chars();
    while let Some(c) = rest.next() {
        match c {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            '[' => {
                let tail = rest.as_str();
                let negated = tail.starts_with('!');
                let body = tail.strip_prefix('!').unwrap_or(tail);
                // A `]` right after the opening is a member of the set, not its end.
                let first = body.chars().next().map_or(0, char::len_utf8);
                let Some(end) = body
                    .get(first..)
                    .and_then(|after| after.find(']'))
                    .map(|at| at.saturating_add(first))
                else {
                    out.push_str("\\[");
                    continue;
                };
                out.push_str(if negated { "[^" } else { "[" });
                for member in body.get(..end)?.chars() {
                    if matches!(member, '\\' | '[' | ']' | '^' | '&' | '~') {
                        out.push('\\');
                    }
                    out.push(member);
                }
                out.push(']');
                rest = body.get(end.saturating_add(1)..)?.chars();
            }
            other => out.push_str(&regex::escape(&other.to_string())),
        }
    }
    out.push('$');
    Regex::new(&out).ok()
}

fn source(raw: Option<&Yaml>, place: &str) -> Result<Source, Unreadable> {
    let Some(entry) = raw.filter(|value| value.as_hash().is_some()) else {
        return Err(unreadable(format!("{place}: `source` must be a mapping")));
    };
    let has = |name| yaml::get(entry, name).is_some();
    if has("file") == has("dir") {
        return Err(unreadable(format!(
            "{place}: `source` needs exactly one of `file` or `dir`"
        )));
    }
    if has("dir") {
        let head = match yaml::get(entry, "head").map(|value| yaml::text(Some(value))) {
            None => Head::Number,
            Some(name) if name == "file-number" => Head::Number,
            Some(name) if name == "file-name" => Head::Name,
            Some(_) => {
                return Err(unreadable(format!(
                    "{place}: `head` must be one of file-name, file-number"
                )));
            }
        };
        let pattern = yaml::get(entry, "match")
            .map_or_else(|| "*".to_owned(), |value| yaml::text(Some(value)));
        let files =
            glob(&pattern).ok_or_else(|| unreadable(format!("{place}: bad `match`: {pattern}")))?;
        return Ok(Source::Folder {
            dir: required(entry, "dir", place)?,
            glob: pattern,
            files,
            head,
        });
    }
    if has("key") == has("pattern") {
        return Err(unreadable(format!(
            "{place}: a `file` source needs exactly one of `key` or `pattern`"
        )));
    }
    if has("key") {
        return Ok(Source::Key {
            file: required(entry, "file", place)?,
            key: required(entry, "key", place)?,
        });
    }
    let text = required(entry, "pattern", place)?;
    let pattern = RegexBuilder::new(&text)
        .multi_line(true)
        .build()
        .map_err(|error| unreadable(format!("{place}: bad `pattern`: {error}")))?;
    // The whole match counts as a capture too.
    if pattern.captures_len() != 2 {
        return Err(unreadable(format!(
            "{place}: `pattern` needs exactly one group"
        )));
    }
    Ok(Source::Pattern {
        file: required(entry, "file", place)?,
        pattern,
    })
}

/// The source of the `release` part of a `versions.yaml` text.
///
/// # Errors
/// The first problem of the declaration, or that it has no `release` part.
pub fn declared(text: &str) -> Result<Source, Unreadable> {
    let data = yaml::parse(text).ok_or_else(|| unreadable(format!("{DECLARATION}: not YAML")))?;
    if yaml::text(yaml::get(&data, "format")) != FORMAT {
        return Err(unreadable(format!(
            "{DECLARATION}: `format` must be {FORMAT}"
        )));
    }
    let parts = yaml::items(yaml::get(&data, "parts"));
    if parts.is_empty() {
        return Err(unreadable(format!(
            "{DECLARATION}: `parts` must be a non-empty list"
        )));
    }
    let mut seen = HashSet::new();
    let mut release = None;
    for (index, entry) in parts.iter().enumerate() {
        let id = required(entry, "id", &format!("{DECLARATION}: parts[{index}]"))?;
        let place = format!("{DECLARATION}: part {id}");
        let kind = required(entry, "kind", &place)?;
        let scheme = required(entry, "scheme", &place)?;
        if !KINDS.contains(&kind.as_str()) || !SCHEMES.contains(&scheme.as_str()) {
            return Err(unreadable(format!(
                "{place}: kind must be one of {}, scheme one of {}",
                KINDS.join(", "),
                SCHEMES.join(", ")
            )));
        }
        let paths = yaml::get(entry, "paths").and_then(Yaml::as_vec);
        if !paths.is_some_and(|list| list.iter().all(|path| path.as_str().is_some())) {
            return Err(unreadable(format!(
                "{place}: `paths` must be a list of globs"
            )));
        }
        if !seen.insert(id.clone()) && id != PART {
            return Err(unreadable(format!("{place}: duplicate id")));
        }
        let found = source(yaml::get(entry, "source"), &place)?;
        if id == PART {
            release = Some(found);
        }
    }
    release.ok_or_else(|| unreadable(format!("{DECLARATION} declares no part with id `{PART}`")))
}

/// A float as text: `1.0` stays `1.0`, `1.10` reads as `1.1`.
fn float(value: f64) -> String {
    format!("{value:?}")
}

fn toml_value(text: &str, key: &str) -> Result<Option<String>, String> {
    let table: toml::Table = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut steps = key.split('.');
    let mut value = steps.next().and_then(|step| table.get(step));
    for step in steps {
        value = value.and_then(|inner| inner.as_table()?.get(step));
    }
    Ok(value.and_then(|value| match value {
        toml::Value::String(text) => Some(text.clone()),
        toml::Value::Integer(number) => Some(number.to_string()),
        toml::Value::Float(number) => Some(float(*number)),
        _ => None,
    }))
}

fn json_value(text: &str, key: &str) -> Result<Option<String>, String> {
    let data: serde_json::Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let value = key
        .split('.')
        .try_fold(&data, |inner, step| inner.as_object()?.get(step));
    Ok(value.and_then(|value| match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) if number.is_f64() => number.as_f64().map(float),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }))
}

fn yaml_value(text: &str, key: &str) -> Result<Option<String>, String> {
    let data = yaml::parse(text).ok_or("not YAML")?;
    let value = key
        .split('.')
        .try_fold(&data, |inner, step| yaml::get(inner, step));
    Ok(value.and_then(|value| match value {
        Yaml::String(text) => Some(text.clone()),
        Yaml::Integer(number) => Some(number.to_string()),
        Yaml::Real(number) => number.parse().ok().map(float),
        _ => None,
    }))
}

/// The version at a dotted key of a file, parsed by its suffix.
///
/// # Errors
/// An unknown suffix, a text that does not parse, or no string or number at the key.
pub fn at_key(file: &str, key: &str, text: &str) -> Result<String, Unreadable> {
    let suffix = file.rsplit_once('.').map(|(_, suffix)| suffix);
    let read = match suffix {
        Some("toml") => toml_value(text, key),
        Some("json") => json_value(text, key),
        Some("yaml" | "yml") => yaml_value(text, key),
        _ => {
            return Err(unreadable(format!(
                "{file}: a `key` source needs a .toml, .json or .yaml file (use `pattern`)"
            )));
        }
    };
    read.map_err(|error| unreadable(format!("{file}: does not parse: {error}")))?
        .ok_or_else(|| unreadable(format!("{file}: key {key} is not a string or number")))
}

/// The version a pattern's group finds in a file.
///
/// # Errors
/// The pattern does not match.
pub fn at_pattern(file: &str, pattern: &Regex, text: &str) -> Result<String, Unreadable> {
    pattern
        .captures(text)
        .and_then(|found| found.get(1))
        .map(|group| group.as_str().to_owned())
        .ok_or_else(|| unreadable(format!("{file}: pattern does not match")))
}

/// The version the newest matching name of a folder carries.
///
/// # Errors
/// No name matches, or the newest one has no leading number where one is asked.
pub fn newest<'a>(
    names: impl IntoIterator<Item = &'a str>,
    dir: &str,
    glob: &str,
    files: &Regex,
    head: Head,
) -> Result<String, Unreadable> {
    let last = names
        .into_iter()
        .filter(|name| files.is_match(name))
        .max()
        .ok_or_else(|| unreadable(format!("{dir}: no file matching {glob}")))?;
    match head {
        Head::Name => Ok(last.to_owned()),
        Head::Number => {
            let number: String = last.chars().take_while(char::is_ascii_digit).collect();
            if number.is_empty() {
                Err(unreadable(format!(
                    "{dir}: newest file {last} has no leading number"
                )))
            } else {
                Ok(number)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::star_takes_the_suffix("*.sql", "0001_a.sql", true)]
    #[case::star_keeps_the_end("*.sql", "a.sqlx", false)]
    #[case::question_is_one_character("v?.txt", "v1.txt", true)]
    #[case::class_range("v[0-9]*", "v2", true)]
    #[case::negated_class("v[!0-9]*", "v2", false)]
    #[case::bracket_inside_class("[]a]", "]", true)]
    #[case::unclosed_class_is_literal("a[b", "a[b", true)]
    #[case::dot_is_literal("a.b", "axb", false)]
    fn a_glob_reads_as_fnmatch(#[case] pattern: &str, #[case] name: &str, #[case] matches: bool) {
        let read = glob(pattern).unwrap();
        assert_eq!(read.is_match(name), matches, "{pattern} on {name}");
    }
}
