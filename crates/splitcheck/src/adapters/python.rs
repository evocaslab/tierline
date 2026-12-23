//! Python: the imports between the files of the repository.
//!
//! Read from the syntax tree (tree-sitter). Imports under `if TYPE_CHECKING:` are left out. Not seen: `importlib`, and
//! a sibling folder that a script adds to `sys.path`.

use std::collections::BTreeSet;

use tree_sitter::Node;

use super::{Language, imports_of, syntax};
use crate::{Graph, ScanError, Tree};

pub(super) struct Python;

impl Language for Python {
    fn name(&self) -> &'static str {
        "python"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["py"]
    }

    fn graphs(&self, tree: &Tree) -> Result<Vec<Graph>, ScanError> {
        let files: BTreeSet<&str> = tree
            .files()
            .iter()
            .map(String::as_str)
            .filter(|path| super::has_extension(path, self.extensions()))
            .collect();
        Ok(vec![Graph {
            unit: "cycle",
            package: None,
            deps: imports_of(tree, &files, |path, text| imports(&files, path, text)),
            unparsed: Vec::new(),
        }])
    }
}

/// The files that the import statements of `importer` name.
fn imports(files: &BTreeSet<&str>, importer: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    syntax::walk(text, &tree_sitter_python::LANGUAGE.into(), |node| {
        let module = node
            .child_by_field_name("module_name")
            .map(|module| syntax::source(module, text));
        match node.kind() {
            "if_statement" => return !is_type_only(node, text),
            "import_statement" | "import_from_statement" => {}
            _ => return true,
        }
        let mut cursor = node.walk();
        let mut names: Vec<&str> = node
            .children_by_field_name("name", &mut cursor)
            .map(|name| {
                // `a.b as c` names `a.b`.
                syntax::source(name.child_by_field_name("name").unwrap_or(name), text)
            })
            .collect();
        let Some(module) = module else {
            found.extend(
                names
                    .into_iter()
                    .filter_map(|name| resolve(files, importer, name)),
            );
            return false;
        };
        // `from a import *`
        if names.is_empty() {
            names.push("");
        }
        let joint = if module.ends_with('.') { "" } else { "." };
        found.extend(names.into_iter().filter_map(|name| {
            // `from a import b` uses the module `a.b` when there is one, else `a`.
            let whole = (!name.is_empty())
                .then(|| resolve(files, importer, &format!("{module}{joint}{name}")));
            whole.flatten().or_else(|| resolve(files, importer, module))
        }));
        false
    });
    found
}

/// `if TYPE_CHECKING:` without an `else`, whose imports do not run.
fn is_type_only(node: Node<'_>, text: &str) -> bool {
    node.child_by_field_name("alternative").is_none()
        && node
            .child_by_field_name("condition")
            .map(|condition| syntax::source(condition, text))
            .is_some_and(|condition| {
                condition == "TYPE_CHECKING" || condition == "typing.TYPE_CHECKING"
            })
}

/// The file of a module name, as seen from `importer`.
fn resolve(files: &BTreeSet<&str>, importer: &str, name: &str) -> Option<String> {
    let dots = name.len() - name.trim_start_matches('.').len();
    let tail = name.trim_start_matches('.').replace('.', "/");
    let folder = importer.rsplit_once('/').map_or("", |(folder, _)| folder);
    let at = |root: &str| {
        let base = [root, tail.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        let package = if base.is_empty() {
            "__init__.py".to_owned()
        } else {
            format!("{base}/__init__.py")
        };
        [format!("{base}.py"), package]
            .into_iter()
            .find(|file| files.contains(file.as_str()))
    };
    if dots > 0 {
        let mut root = folder;
        for _ in 1..dots {
            root = root.rsplit_once('/').map_or("", |(above, _)| above);
        }
        return at(root);
    }
    if tail.is_empty() {
        return None;
    }
    // The nearest folder above the importer that holds the name is an import root.
    let mut root = folder;
    loop {
        if let Some(file) = at(root) {
            return Some(file);
        }
        if root.is_empty() {
            break;
        }
        root = root.rsplit_once('/').map_or("", |(above, _)| above);
    }
    // Elsewhere (a `src` layout) only a name that one file or package has: a lone word may be an outside module.
    let module = format!("{tail}.py");
    let package = format!("{tail}/__init__.py");
    let mut matching = files.iter().filter(|file| {
        let is = |end: &str| {
            file.strip_suffix(end)
                .is_some_and(|root| root.ends_with('/'))
        };
        is(&package) || (tail.contains('/') && is(&module))
    });
    let found = matching.next()?;
    matching.next().is_none().then(|| (*found).to_owned())
}
