//! What the adapters say about dependencies, and what is wrong with them: cycles and forbidden uses.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Config, Finding};

/// One use of `to` by `from`, both as repository paths (an outside dependency is its name), seen in `file`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dep {
    /// The module, file or package that uses.
    pub from: String,
    /// What it uses.
    pub to: String,
    /// The file that has the use.
    pub file: String,
}

/// The dependencies that can form a cycle together.
#[derive(Debug, Default)]
pub struct Graph {
    /// The unit of its cycles: `cycle` for modules and files, `crate-cycle` for packages.
    pub unit: &'static str,
    /// The package whose own `cycle-modules` counts.
    pub package: Option<String>,
    /// The uses inside the repository and, for packages, of outside dependencies.
    pub deps: Vec<Dep>,
    /// The files whose uses could not be read.
    pub unparsed: Vec<String>,
}

/// Cycles and forbidden uses of one graph.
pub(crate) fn findings(graph: &Graph, config: &Config) -> Vec<Finding> {
    let mut edges: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
    let mut forbidden: BTreeMap<(&str, &str), (BTreeSet<&str>, &str)> = BTreeMap::new();
    for dep in &graph.deps {
        if dep.from == dep.to {
            continue;
        }
        edges
            .entry(&dep.from)
            .or_default()
            .entry(&dep.to)
            .or_insert(&dep.file);
        if let Some(reason) = config.forbids(&dep.from, &dep.to) {
            forbidden
                .entry((&dep.from, &dep.to))
                .or_insert_with(|| (BTreeSet::new(), reason))
                .0
                .insert(&dep.file);
        }
    }
    let limit = config.cycle_modules(graph.package.as_deref());
    let mut found = Vec::new();
    for group in cycles(&edges) {
        let size = group.len() as u64;
        if size <= limit {
            continue;
        }
        // One finding per member: a member that joins is new, a cycle that shrinks passes.
        for &member in &group {
            let inside = edges
                .get(member)
                .into_iter()
                .flatten()
                .filter(|(to, _)| group.contains(*to))
                .map(|(to, file)| format!("-> {to} ({file})"))
                .collect::<Vec<_>>();
            found.push(Finding {
                unit: graph.unit,
                path: member.to_owned(),
                measure: size,
                limit,
                detail: inside.join(", "),
            });
        }
    }
    found.extend(
        forbidden
            .into_iter()
            .map(|((from, to), (files, reason))| Finding {
                unit: "forbidden",
                path: format!("{from} -> {to}"),
                measure: files.len() as u64,
                limit: 0,
                detail: format!(
                    "{reason} ({})",
                    files.into_iter().collect::<Vec<_>>().join(", ")
                ),
            }),
    );
    found.extend(graph.unparsed.iter().map(|file| Finding {
        unit: "unparsed",
        path: file.clone(),
        measure: 1,
        limit: 0,
        detail: String::new(),
    }));
    found
}

/// The groups of two or more nodes that reach each other.
fn cycles<'a>(edges: &BTreeMap<&'a str, BTreeMap<&'a str, &str>>) -> Vec<BTreeSet<&'a str>> {
    let reach: BTreeMap<&str, BTreeSet<&str>> = edges
        .keys()
        .map(|&from| {
            let mut seen = BTreeSet::new();
            let mut next = vec![from];
            while let Some(at) = next.pop() {
                for &to in edges.get(at).into_iter().flat_map(BTreeMap::keys) {
                    if seen.insert(to) {
                        next.push(to);
                    }
                }
            }
            (from, seen)
        })
        .collect();
    let mut done = BTreeSet::new();
    let mut found = Vec::new();
    for (&from, seen) in &reach {
        if done.contains(from) || !seen.contains(from) {
            continue;
        }
        let group: BTreeSet<&str> = seen
            .iter()
            .copied()
            .filter(|&to| reach.get(to).is_some_and(|back| back.contains(from)))
            .collect();
        done.extend(group.iter().copied());
        if group.len() > 1 {
            found.push(group);
        }
    }
    found
}

/// Whether `pattern` names `path` or a folder above it; `*` stands for any text.
pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        None => path
            .strip_prefix(pattern)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
        Some((head, tail)) => path.strip_prefix(head).is_some_and(|rest| {
            rest.char_indices()
                .map(|(at, _)| at)
                .chain([rest.len()])
                .any(|at| rest.get(at..).is_some_and(|left| matches(tail, left)))
        }),
    }
}
