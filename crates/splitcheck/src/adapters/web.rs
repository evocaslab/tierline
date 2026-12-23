//! JavaScript, TypeScript and Vue: the imports between the files of the repository.
//!
//! Read line by line: relative paths, and `@/` for the `src` folder of the nearest `package.json`. `import type` is
//! left out. Not seen: other aliases and paths built at run time.

use std::collections::BTreeSet;

use super::{Language, imports_of};
use crate::{Graph, ScanError, Tree};

const ENDINGS: [&str; 7] = [
    "",
    ".ts",
    ".js",
    ".vue",
    "/index.ts",
    "/index.js",
    "/index.vue",
];

pub(super) struct Web;

impl Language for Web {
    fn name(&self) -> &'static str {
        "web"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["js", "ts", "vue"]
    }

    fn graphs(&self, tree: &Tree) -> Result<Vec<Graph>, ScanError> {
        let files: BTreeSet<&str> = tree
            .files()
            .iter()
            .map(String::as_str)
            .filter(|path| super::has_extension(path, self.extensions()))
            .collect();
        let packages: BTreeSet<&str> = tree
            .files()
            .iter()
            .filter_map(|path| path.strip_suffix("package.json"))
            .collect();
        Ok(vec![Graph {
            unit: "cycle",
            package: None,
            deps: imports_of(tree, &files, |path, text| {
                specifiers(text)
                    .into_iter()
                    .filter_map(|name| resolve(&files, &packages, path, name))
                    .collect()
            }),
            unparsed: Vec::new(),
        }])
    }
}

/// The quoted module names that a file imports at run time.
fn specifiers(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut type_only = false;
    for line in text.lines() {
        let code = line.trim();
        if ["//", "*", "/*"]
            .iter()
            .any(|start| code.starts_with(start))
        {
            continue;
        }
        type_only |= code.starts_with("import type ") || code.starts_with("export type {");
        let parts: Vec<&str> = code.split(['\'', '"']).collect();
        if type_only {
            // The statement ends at its module name, or without one.
            type_only = parts.len() == 1 && !code.ends_with(';') && !code.ends_with('}');
            continue;
        }
        for pair in parts.windows(2).step_by(2) {
            let before = pair[0].trim_end();
            if ["from", "import", "import(", "require("]
                .iter()
                .any(|word| before.ends_with(word))
            {
                found.push(pair[1]);
            }
        }
    }
    found
}

fn resolve(
    files: &BTreeSet<&str>,
    packages: &BTreeSet<&str>,
    importer: &str,
    name: &str,
) -> Option<String> {
    let name = name.split_once('?').map_or(name, |(path, _)| path);
    let mut parts: Vec<&str> = importer.split('/').collect();
    parts.pop();
    let rest = if let Some(rest) = name.strip_prefix("@/") {
        // The longest folder of a `package.json` above the importer.
        let package = packages
            .iter()
            .filter(|folder| importer.starts_with(**folder))
            .max_by_key(|folder| folder.len())?;
        parts = package.split('/').filter(|part| !part.is_empty()).collect();
        parts.push("src");
        rest
    } else if name.starts_with('.') {
        name
    } else {
        return None;
    };
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    let base = parts.join("/");
    // TypeScript sources are imported by the name of their output.
    let source = base.strip_suffix(".js").map(|stem| format!("{stem}.ts"));
    ENDINGS
        .iter()
        .map(|ending| format!("{base}{ending}"))
        .chain(source)
        .find(|file| files.contains(file.as_str()))
}
