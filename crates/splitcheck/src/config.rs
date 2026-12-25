//! `splitcheck.toml`: the limits and the recorded baseline.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::{Finding, ScanError, deps};

const FILE_LINES: u64 = 1_500;
const PACKAGE_LINES: u64 = 30_000;
const TEST_BINARIES: u64 = 1;
const CYCLE_MODULES: u64 = 1;
const BASELINE: &str = "[baseline]";
const LANGUAGES: [&str; 4] = ["rust", "python", "web", "shell"];

/// The config file.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    limits: Limits,
    packages: BTreeMap<String, Package>,
    forbidden: Vec<Forbidden>,
    /// The recorded units; without the table every unit over a limit fails.
    pub baseline: Option<BTreeMap<String, u64>>,
}

/// A dependency that must not be: `from` and `to` are paths (or, for `to`, an outside crate).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Forbidden {
    from: String,
    to: String,
    reason: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct Limits {
    file_lines: Option<u64>,
    package_lines: Option<u64>,
    test_binaries: Option<u64>,
    cycle_modules: Option<u64>,
    language: BTreeMap<String, LanguageLimits>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct LanguageLimits {
    file_lines: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
#[expect(
    clippy::struct_field_names,
    reason = "the fields are named as the keys of [packages]"
)]
struct Package {
    reason: String,
    package_lines: Option<u64>,
    test_binaries: Option<u64>,
    cycle_modules: Option<u64>,
}

impl Config {
    /// Read the file; `None` when it is not there.
    ///
    /// # Errors
    ///
    /// When it is there and cannot be read, or says something unknown.
    pub fn load(path: &Path) -> Result<Option<Self>, ScanError> {
        let failed = |why: String| ScanError::Config(format!("{}: {why}", path.display()));
        // omma:ignore rust-fs-dynamic-path the config file the caller names, read-only
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(error.to_string())),
        };
        let config: Self =
            toml::from_str(&text).map_err(|error| failed(error.message().to_owned()))?;
        for (name, package) in &config.packages {
            if package.reason.trim().is_empty() {
                return Err(failed(format!(
                    "packages.{name}: refused, it has no reason"
                )));
            }
        }
        if config
            .forbidden
            .iter()
            .any(|rule| rule.reason.trim().is_empty())
        {
            return Err(failed(
                "forbidden: refused, a rule has no reason".to_owned(),
            ));
        }
        if let Some(name) = config
            .limits
            .language
            .keys()
            .find(|name| !LANGUAGES.contains(&name.as_str()))
        {
            return Err(failed(format!("limits.language.{name}: no such language")));
        }
        Ok(Some(config))
    }

    pub(crate) fn file_lines(&self, language: &str) -> u64 {
        self.limits
            .language
            .get(language)
            .and_then(|own| own.file_lines)
            .or(self.limits.file_lines)
            .unwrap_or(FILE_LINES)
    }

    pub(crate) fn package_lines(&self, name: &str) -> u64 {
        self.packages
            .get(name)
            .and_then(|own| own.package_lines)
            .or(self.limits.package_lines)
            .unwrap_or(PACKAGE_LINES)
    }

    pub(crate) fn test_binaries(&self, name: &str) -> u64 {
        self.packages
            .get(name)
            .and_then(|own| own.test_binaries)
            .or(self.limits.test_binaries)
            .unwrap_or(TEST_BINARIES)
    }

    /// The largest cycle that is not named; 1 names every cycle.
    pub(crate) fn cycle_modules(&self, package: Option<&str>) -> u64 {
        package
            .and_then(|name| self.packages.get(name))
            .and_then(|own| own.cycle_modules)
            .or(self.limits.cycle_modules)
            .unwrap_or(CYCLE_MODULES)
    }

    /// Why `from` must not use `to`, when a rule says so.
    pub(crate) fn forbids(&self, from: &str, to: &str) -> Option<&str> {
        self.forbidden
            .iter()
            .find(|rule| deps::matches(&rule.from, from) && deps::matches(&rule.to, to))
            .map(|rule| rule.reason.as_str())
    }
}

/// Write `findings` as the `[baseline]` table of the file, keeping the text above it.
///
/// # Errors
///
/// When the file cannot be read or written, or has another table after `[baseline]`.
pub fn record(path: &Path, findings: &[Finding]) -> Result<(), ScanError> {
    let failed = |why: String| ScanError::Config(format!("{}: {why}", path.display()));
    // omma:ignore rust-fs-dynamic-path the config file the caller names
    let old = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(failed(error.to_string())),
    };
    let lines: Vec<&str> = old.lines().collect();
    // a header may carry a comment, and a table may be indented
    let at = lines.iter().position(|line| {
        line.split('#')
            .next()
            .is_some_and(|head| head.trim() == BASELINE)
    });
    if at.is_some_and(|at| {
        lines[at + 1..]
            .iter()
            .any(|line| line.trim_start().starts_with('['))
    }) {
        return Err(failed(format!("{BASELINE} must be the last table")));
    }
    let mut text = lines[..at.unwrap_or(lines.len())].join("\n");
    text.truncate(text.trim_end().len());
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    let units: BTreeMap<String, u64> = findings
        .iter()
        .map(|finding| (finding.id(), finding.measure))
        .collect();
    let table = toml::to_string(&BTreeMap::from([("baseline", units)]))
        .map_err(|error| failed(error.to_string()))?;
    // An empty map is written as nothing, and no table would mean "every unit fails".
    if findings.is_empty() {
        text.push_str(BASELINE);
        text.push('\n');
    } else {
        text.push_str(&table);
    }
    // omma:ignore rust-fs-dynamic-path the config file the caller names, written only on --record
    std::fs::write(path, text).map_err(|error| failed(error.to_string()))
}
