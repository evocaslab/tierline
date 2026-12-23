//! One adapter per language behind [`Language`].

mod graph;
mod rust;

use crate::{Config, Finding, ScanError, Tree};

/// What `splitcheck` needs to know about one language.
pub trait Language: Sync {
    /// Its name in `[limits.language.<name>]`.
    fn name(&self) -> &'static str;
    /// The extensions of its source files.
    fn extensions(&self) -> &'static [&'static str];
    /// Its units beyond single files: packages and the like. None by default.
    ///
    /// # Errors
    ///
    /// When a manifest cannot be parsed.
    fn units(&self, _tree: &Tree, _config: &Config) -> Result<Vec<Finding>, ScanError> {
        Ok(Vec::new())
    }
}

/// A language that is only its source files.
struct Files {
    name: &'static str,
    extensions: &'static [&'static str],
}

impl Language for Files {
    fn name(&self) -> &'static str {
        self.name
    }
    fn extensions(&self) -> &'static [&'static str] {
        self.extensions
    }
}

/// Every adapter.
pub(crate) fn all() -> [&'static dyn Language; 4] {
    [
        &rust::Rust,
        &Files {
            name: "python",
            extensions: &["py"],
        },
        &Files {
            name: "web",
            extensions: &["js", "ts", "vue"],
        },
        &Files {
            name: "shell",
            extensions: &["sh"],
        },
    ]
}

/// The hand-written files of the language over its line limit.
pub(crate) fn large_files(tree: &Tree, config: &Config, language: &dyn Language) -> Vec<Finding> {
    let limit = config.file_lines(language.name());
    tree.files()
        .iter()
        .filter(|path| has_extension(path, language.extensions()))
        .filter_map(|path| {
            let text = tree.read(path)?;
            let measure = text.lines().count() as u64;
            (measure > limit && tree.hand_written(path, &text)).then(|| Finding {
                unit: "file",
                path: path.clone(),
                measure,
                limit,
                detail: String::new(),
            })
        })
        .collect()
}

fn has_extension(path: &str, extensions: &[&str]) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extensions.contains(&extension))
}
