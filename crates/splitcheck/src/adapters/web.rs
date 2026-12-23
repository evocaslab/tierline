//! JavaScript, TypeScript and Vue: the imports between the files of the repository.
//!
//! Read from the syntax tree (tree-sitter): relative paths, and `@/` for the `src` folder of the nearest
//! `package.json`. `import type` is left out. Not seen: other aliases and paths built at run time.

use std::collections::BTreeSet;

use super::{Language, imports_of, syntax};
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
                specifiers(path, text)
                    .into_iter()
                    .filter_map(|name| resolve(&files, &packages, path, name))
                    .collect()
            }),
            unparsed: Vec::new(),
        }])
    }
}

/// The code of a file: for a Vue component, what its `<script>` blocks hold.
fn scripts<'a>(path: &str, text: &'a str) -> Vec<&'a str> {
    if !super::has_extension(path, &["vue"]) {
        return vec![text];
    }
    text.split("<script")
        .skip(1)
        .filter_map(|block| block.split_once('>')?.1.split("</script>").next())
        .collect()
}

/// The quoted module names that a file imports at run time.
fn specifiers<'a>(path: &str, text: &'a str) -> Vec<&'a str> {
    // TypeScript reads `<T>value` where JSX would read a tag, so plain JavaScript takes the TSX grammar.
    let grammar = if super::has_extension(path, &["js"]) {
        tree_sitter_typescript::LANGUAGE_TSX
    } else {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT
    };
    let mut found = Vec::new();
    for code in scripts(path, text) {
        syntax::walk(code, &grammar.into(), |node| {
            let named = match node.kind() {
                "import_statement" | "export_statement" => {
                    let mut cursor = node.walk();
                    if node
                        .children(&mut cursor)
                        .any(|child| child.kind() == "type")
                    {
                        return false;
                    }
                    node.child_by_field_name("source")
                }
                "call_expression" => node
                    .child_by_field_name("function")
                    .filter(|function| {
                        ["import", "require"].contains(&syntax::source(*function, code))
                    })
                    .and_then(|_| node.child_by_field_name("arguments")?.named_child(0))
                    .filter(|argument| argument.kind() == "string"),
                _ => None,
            };
            if let Some(name) = named {
                found.push(syntax::source(name, code).trim_matches(['\'', '"']));
            }
            true
        });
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
