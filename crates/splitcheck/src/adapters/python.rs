//! Python: the imports between the files of the repository.
//!
//! Read line by line. Imports under `if TYPE_CHECKING:` are left out. Not seen: `importlib`, and a sibling folder
//! that a script adds to `sys.path`.

use std::collections::BTreeSet;

use super::{Language, imports_of};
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
            deps: imports_of(tree, &files, |path, text| {
                statements(text)
                    .iter()
                    .flat_map(|statement| targets(&files, path, statement))
                    .collect()
            }),
            unparsed: Vec::new(),
        }])
    }
}

/// The import statements of a file, each on one line.
fn statements(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut quote: Option<&str> = None;
    let mut type_only: Option<usize> = None;
    let mut open: Option<String> = None;
    for line in text.lines() {
        let code = line.trim();
        if let Some(mark) = quote {
            if code.matches(mark).count() % 2 == 1 {
                quote = None;
            }
            continue;
        }
        let code = code
            .split_once('#')
            .map_or(code, |(code, _)| code.trim_end());
        if let Some(mark) = ["\"\"\"", "'''"]
            .into_iter()
            .find(|mark| code.matches(mark).count() % 2 == 1)
        {
            quote = Some(mark);
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if let Some(outer) = type_only {
            if code.is_empty() || indent > outer {
                continue;
            }
            type_only = None;
        }
        if code.starts_with("if TYPE_CHECKING") || code.starts_with("if typing.TYPE_CHECKING") {
            type_only = Some(indent);
            continue;
        }
        let mut statement = match open.take() {
            Some(start) => format!("{start} {code}"),
            None if code.starts_with("import ") || code.starts_with("from ") => code.to_owned(),
            None => continue,
        };
        if statement.ends_with('\\') {
            statement.pop();
            open = Some(statement);
        } else if statement.contains('(') && !statement.contains(')') {
            open = Some(statement);
        } else {
            found.push(statement.replace(['(', ')'], " "));
        }
    }
    found
}

/// The files that one statement of `importer` names.
fn targets(files: &BTreeSet<&str>, importer: &str, statement: &str) -> Vec<String> {
    let first_word = |name: &str| name.split_whitespace().next().unwrap_or("").to_owned();
    if let Some(names) = statement.strip_prefix("import ") {
        return names
            .split(',')
            .filter_map(|name| resolve(files, importer, &first_word(name)))
            .collect();
    }
    let Some((module, names)) = statement
        .strip_prefix("from ")
        .and_then(|rest| rest.split_once(" import "))
    else {
        return Vec::new();
    };
    let module = module.trim();
    names
        .split(',')
        .filter_map(|name| {
            let name = first_word(name);
            let joint = if module.ends_with('.') { "" } else { "." };
            // `from a import b` uses the module `a.b` when there is one, else `a`.
            resolve(files, importer, &format!("{module}{joint}{name}"))
                .or_else(|| resolve(files, importer, module))
        })
        .collect()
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
