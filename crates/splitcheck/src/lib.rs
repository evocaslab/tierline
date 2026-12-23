//! `splitcheck`: what in a git checkout is big enough to split, and the ratchet that keeps it from growing.

mod adapters;
mod config;
mod tree;

use std::collections::BTreeMap;

use serde::Serialize;

pub use adapters::Language;
pub use config::{Config, record};
pub use tree::Tree;

/// How much over its record a unit may grow, in percent, so that a small fix in a big file still lands.
const SLACK_PERCENT: u64 = 2;

/// Why a checkout could not be judged: never a pass.
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    /// `git` could not list the files.
    #[error("git ls-files failed in {0}")]
    Git(String),
    /// The config file is wrong or cannot be written.
    #[error("{0}")]
    Config(String),
    /// A `Cargo.toml` cannot be parsed.
    #[error("{0}")]
    Manifest(String),
}

/// One thing over its limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// `file`, `package`, `test-binaries`, `cycle` or `unparsed`.
    pub unit: &'static str,
    /// The file, or the package folder (`.` at the root).
    pub path: String,
    /// Lines, or the count of binaries, modules or files.
    pub measure: u64,
    /// The limit it is over.
    pub limit: u64,
    /// The modules of a cycle, or the files that are not parsed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

impl Finding {
    /// The name of the unit in a baseline.
    #[must_use]
    pub fn id(&self) -> String {
        format!("{} {}", self.unit, self.path)
    }

    /// Whether the unit is new against `baseline`, or over its record by more than the slack. Without a baseline every
    /// finding is.
    #[must_use]
    pub fn fails(&self, baseline: Option<&BTreeMap<String, u64>>) -> bool {
        baseline
            .and_then(|recorded| recorded.get(&self.id()))
            .is_none_or(|&old| self.measure > old.saturating_add(old * SLACK_PERCENT / 100))
    }
}

/// Every unit of the tree over its limit, in the order of their names.
///
/// # Errors
///
/// When a manifest cannot be parsed.
pub fn scan(tree: &Tree, config: &Config) -> Result<Vec<Finding>, ScanError> {
    let mut found = Vec::new();
    for language in adapters::all() {
        found.extend(adapters::large_files(tree, config, language));
        found.extend(language.units(tree, config)?);
    }
    found.sort_by_key(Finding::id);
    Ok(found)
}
