//! The uses between the top-level modules of one package, and the cycles in them.
//!
//! Read from the syntax tree: `crate::` and `super::` paths, `use` trees, `crate::` in macro arguments, and names the
//! crate root re-exports. Test code is left out. Not seen: `#[path]`, glob re-exports of the root, paths in strings
//! and paths a macro builds.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{Attribute, Item, UseTree};

/// What the module graph says.
#[derive(Debug, Default)]
pub(super) struct Modules {
    pub cycles: Vec<Vec<String>>,
    pub cycle_edges: Vec<String>,
    pub unparsed: Vec<String>,
}

/// `from -> to`, with the first file that has the use.
type Edges = BTreeMap<String, BTreeMap<String, String>>;

/// The module path of a file under `src/`; `None` for a binary of its own and for test files.
fn module_path(file: &str) -> Option<Vec<&str>> {
    let rest = file.strip_prefix("src/")?.strip_suffix(".rs")?;
    let mut path: Vec<&str> = rest.split('/').collect();
    if path.first() == Some(&"bin") || path.contains(&"tests") {
        return None;
    }
    if path.last() == Some(&"mod") || matches!(path.as_slice(), ["lib" | "main"]) {
        path.pop();
    }
    Some(path)
}

/// The graph of the `(file under the package, text)` pairs.
pub(super) fn modules(sources: &[(&str, String)]) -> Modules {
    let mut found = Modules::default();
    let mut parsed = Vec::new();
    for (file, text) in sources {
        let Some(path) = module_path(file) else {
            continue;
        };
        match syn::parse_file(text) {
            Ok(tree) => parsed.push((*file, path, tree)),
            Err(_) => found.unparsed.push((*file).to_owned()),
        }
    }
    let nodes: BTreeSet<String> = parsed
        .iter()
        .filter_map(|(_, path, _)| path.first().map(|&first| first.to_owned()))
        .collect();
    let mut reexports = BTreeMap::new();
    for (_, path, tree) in &parsed {
        if path.is_empty() {
            root_reexports(&tree.items, &nodes, &mut reexports);
        }
    }
    let mut edges = Edges::new();
    for (file, path, tree) in &parsed {
        let Some(&from) = path.first() else {
            continue;
        };
        let mut uses = Uses {
            module: path.iter().map(|&part| part.to_owned()).collect(),
            names: BTreeSet::new(),
        };
        uses.visit_file(tree);
        for name in uses.names {
            let to = if nodes.contains(&name) {
                &name
            } else if let Some(module) = reexports.get(&name) {
                module
            } else {
                continue;
            };
            if to != from {
                edges
                    .entry(from.to_owned())
                    .or_default()
                    .entry(to.clone())
                    .or_insert_with(|| (*file).to_owned());
            }
        }
    }
    found.cycles = cycles(&edges);
    for cycle in &found.cycles {
        for from in cycle {
            for (to, file) in edges.get(from).into_iter().flatten() {
                if cycle.contains(to) {
                    found.cycle_edges.push(format!("{from} -> {to} ({file})"));
                }
            }
        }
    }
    found
}

/// `use a::B;` in the crate root makes `crate::B` a use of the module `a`.
fn root_reexports(items: &[Item], nodes: &BTreeSet<String>, found: &mut BTreeMap<String, String>) {
    fn names(tree: &UseTree, module: &str, found: &mut BTreeMap<String, String>) {
        match tree {
            UseTree::Path(path) => names(&path.tree, module, found),
            UseTree::Name(name) => {
                found.insert(name.ident.to_string(), module.to_owned());
            }
            UseTree::Rename(rename) => {
                found.insert(rename.rename.to_string(), module.to_owned());
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    names(tree, module, found);
                }
            }
            UseTree::Glob(_) => {}
        }
    }
    for item in items {
        let Item::Use(item) = item else {
            continue;
        };
        let mut tree = &item.tree;
        // `use crate::a::B` and `use self::a::B` name the same module as `use a::B`.
        while let UseTree::Path(path) = tree {
            let first = path.ident.to_string();
            if first != "crate" && first != "self" {
                if nodes.contains(&first) {
                    names(&path.tree, &first, found);
                }
                break;
            }
            tree = &path.tree;
        }
    }
}

/// The first names under the crate root that one file uses.
struct Uses {
    /// The module path of the code being read.
    module: Vec<String>,
    names: BTreeSet<String>,
}

impl Uses {
    /// A path as its segments: note the top-level name it reaches.
    fn path(&mut self, segments: &[String]) {
        let supers = segments.iter().take_while(|part| *part == "super").count();
        let target = if segments.first().is_some_and(|part| part == "crate") {
            segments.get(1)
        } else if supers > 0 && supers <= self.module.len() {
            match self.module.len() - supers {
                0 => segments.get(supers),
                _ => None,
            }
        } else {
            None
        };
        if let Some(target) = target {
            self.names.insert(target.clone());
        }
    }

    fn use_tree(&mut self, prefix: &mut Vec<String>, tree: &UseTree) {
        match tree {
            UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.use_tree(prefix, &path.tree);
                prefix.pop();
            }
            UseTree::Name(name) => {
                prefix.push(name.ident.to_string());
                self.path(prefix);
                prefix.pop();
            }
            UseTree::Rename(rename) => {
                prefix.push(rename.ident.to_string());
                self.path(prefix);
                prefix.pop();
            }
            UseTree::Glob(_) => self.path(prefix),
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.use_tree(prefix, tree);
                }
            }
        }
    }

    /// `crate::name` among the tokens of a macro.
    fn tokens(&mut self, tokens: TokenStream) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            match token {
                TokenTree::Group(group) => self.tokens(group.stream()),
                TokenTree::Ident(ident) if ident == "crate" => {
                    if let [
                        TokenTree::Punct(first),
                        TokenTree::Punct(second),
                        TokenTree::Ident(name),
                        ..,
                    ] = &tokens[index + 1..]
                        && first.as_char() == ':'
                        && second.as_char() == ':'
                    {
                        self.names.insert(name.to_string());
                    }
                }
                _ => {}
            }
        }
    }
}

/// `#[cfg(test)]`.
fn is_test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && attribute
                .parse_args::<syn::Ident>()
                .is_ok_and(|ident| ident == "test")
    })
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
        if is_test_only(&i.attrs) {
            return;
        }
        self.module.push(i.ident.to_string());
        visit::visit_item_mod(self, i);
        self.module.pop();
    }

    fn visit_item_fn(&mut self, i: &'ast syn::ItemFn) {
        if !is_test_only(&i.attrs) {
            visit::visit_item_fn(self, i);
        }
    }

    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        if !is_test_only(&i.attrs) {
            visit::visit_item_impl(self, i);
        }
    }

    fn visit_item_use(&mut self, i: &'ast syn::ItemUse) {
        if !is_test_only(&i.attrs) {
            self.use_tree(&mut Vec::new(), &i.tree);
        }
    }

    /// `pub(in crate::a)` is no use of `a`.
    fn visit_visibility(&mut self, _i: &'ast syn::Visibility) {}

    fn visit_path(&mut self, i: &'ast syn::Path) {
        let segments: Vec<String> = i
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        self.path(&segments);
        visit::visit_path(self, i);
    }

    fn visit_macro(&mut self, i: &'ast syn::Macro) {
        self.tokens(i.tokens.clone());
        visit::visit_macro(self, i);
    }
}

/// The groups of two or more modules that reach each other, the largest first.
fn cycles(edges: &Edges) -> Vec<Vec<String>> {
    let reach: BTreeMap<&str, BTreeSet<&str>> = edges
        .keys()
        .map(|from| {
            let mut seen = BTreeSet::new();
            let mut next = vec![from.as_str()];
            while let Some(at) = next.pop() {
                for to in edges.get(at).into_iter().flat_map(BTreeMap::keys) {
                    if seen.insert(to.as_str()) {
                        next.push(to);
                    }
                }
            }
            (from.as_str(), seen)
        })
        .collect();
    let mut done = BTreeSet::new();
    let mut found = Vec::new();
    for (&from, seen) in &reach {
        if done.contains(from) || !seen.contains(from) {
            continue;
        }
        let group: Vec<String> = seen
            .iter()
            .filter(|&&to| reach.get(to).is_some_and(|back| back.contains(from)))
            .map(|&to| {
                done.insert(to);
                to.to_owned()
            })
            .collect();
        if group.len() > 1 {
            found.push(group);
        }
    }
    found.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    found
}
