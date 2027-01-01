//! Rust: per Cargo package its source lines, its integration-test binaries, what it depends on and the uses between
//! its top-level modules.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use toml::{Table, Value};

use super::{Language, graph};
use crate::{Config, Dep, Finding, Graph, ScanError, Tree};

pub(super) struct Rust;

struct Package {
    name: String,
    dir: String,
    manifest: Table,
}

impl Package {
    /// What the paths of its files start with.
    fn folder(&self) -> String {
        if self.dir == "." {
            String::new()
        } else {
            format!("{}/", self.dir)
        }
    }
}

impl Language for Rust {
    fn name(&self) -> &'static str {
        "rust"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["rs"]
    }

    fn units(&self, tree: &Tree, config: &Config) -> Result<Vec<Finding>, ScanError> {
        let packages = packages(tree)?;
        Ok(packages
            .iter()
            .zip(owned(tree, &packages))
            .flat_map(|(package, files)| one(tree, config, package, &files))
            .collect())
    }

    fn graphs(&self, tree: &Tree) -> Result<Vec<Graph>, ScanError> {
        let packages = packages(tree)?;
        let mut graphs = vec![crate_graph(tree, &packages)?];
        for (package, files) in packages.iter().zip(owned(tree, &packages)) {
            let mut modules = graph::modules(&package.folder(), &sources(tree, package, &files));
            modules.package = Some(package.name.clone());
            graphs.push(modules);
        }
        Ok(graphs)
    }
}

/// The files of each package, relative to its folder: the deepest package folder that holds a file owns it.
fn owned<'a>(tree: &'a Tree, packages: &[Package]) -> Vec<Vec<&'a str>> {
    let mut owners: Vec<usize> = (0..packages.len()).collect();
    owners.sort_by_key(|&index| Reverse(depth(&packages[index].dir)));
    let mut owned: Vec<Vec<&str>> = vec![Vec::new(); packages.len()];
    for file in tree.files() {
        if let Some((index, rest)) = owners
            .iter()
            .find_map(|&index| inside(file, &packages[index].dir).map(|rest| (index, rest)))
        {
            owned[index].push(rest);
        }
    }
    owned
}

/// How deep the folder `dir` is, for picking the nearest of nested ones: the root is below every other.
fn depth(dir: &str) -> usize {
    if dir == "." { 0 } else { dir.len() }
}

/// `path` relative to the folder `dir`, `None` when it is not inside it.
fn inside<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    if dir == "." {
        Some(path)
    } else {
        path.strip_prefix(dir)?.strip_prefix('/')
    }
}

/// Every `Cargo.toml` with a `[package]`.
fn packages(tree: &Tree) -> Result<Vec<Package>, ScanError> {
    Ok(manifests(tree)?
        .into_iter()
        .filter_map(|(dir, manifest)| {
            let name = manifest
                .get("package")
                .and_then(|package| package.get("name"))
                .and_then(Value::as_str)?
                .to_owned();
            Some(Package {
                name,
                dir,
                manifest,
            })
        })
        .collect())
}

/// Every `Cargo.toml`, with its folder.
fn manifests(tree: &Tree) -> Result<Vec<(String, Table)>, ScanError> {
    let mut found = Vec::new();
    for path in tree.files() {
        let dir = match path.strip_suffix("Cargo.toml") {
            Some("") => ".",
            Some(folder) => match folder.strip_suffix('/') {
                Some(folder) => folder,
                None => continue,
            },
            None => continue,
        };
        // A tracked file that is deleted in the tree, or a copied or generated one.
        let Some(text) = written(tree, path) else {
            continue;
        };
        let manifest: Table = text.parse().map_err(|error: toml::de::Error| {
            ScanError::Manifest(format!("{path}: {}", error.message()))
        })?;
        found.push((dir.to_owned(), manifest));
    }
    Ok(found)
}

/// The integration-test binaries: what cargo discovers in `tests/`, and the other `[[test]]` paths.
fn test_binaries(tree: &Tree, package: &Package, files: &[&str]) -> u64 {
    let auto = package
        .manifest
        .get("package")
        .and_then(|table| table.get("autotests"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let discovered: BTreeSet<&str> = files
        .iter()
        .copied()
        .filter(|file| {
            auto && file.strip_prefix("tests/").is_some_and(|rest| {
                super::has_extension(rest, &["rs"])
                    && rest
                        .split_once('/')
                        .is_none_or(|(_, inner)| inner == "main.rs")
            })
        })
        .filter(|file| written(tree, &format!("{}{file}", package.folder())).is_some())
        .collect();
    let declared = package
        .manifest
        .get("test")
        .and_then(Value::as_array)
        .map_or(0, |tests| {
            tests
                .iter()
                .filter(|test| {
                    test.get("path")
                        .and_then(Value::as_str)
                        .is_none_or(|path| !discovered.contains(path.trim_start_matches("./")))
                })
                // A `[[test]]` with a name only configures a discovered binary.
                .filter(|test| !auto || test.get("path").is_some())
                .count()
        });
    (discovered.len() + declared) as u64
}

fn one(tree: &Tree, config: &Config, package: &Package, files: &[&str]) -> Vec<Finding> {
    let finding = |unit, measure, limit| Finding {
        unit,
        path: package.dir.clone(),
        measure,
        limit,
        detail: String::new(),
    };
    let mut found = Vec::new();
    let lines: u64 = sources(tree, package, files)
        .iter()
        .map(|(_, text)| text.lines().count() as u64)
        .sum();
    let limit = config.package_lines(&package.name);
    if lines > limit {
        found.push(finding("package", lines, limit));
    }
    let binaries = test_binaries(tree, package, files);
    let limit = config.test_binaries(&package.name);
    if binaries > limit {
        found.push(finding("test-binaries", binaries, limit));
    }
    found
}

/// The hand-written `.rs` files under `src/` of a package, with their text.
fn sources<'a>(tree: &Tree, package: &Package, files: &[&'a str]) -> Vec<(&'a str, String)> {
    files
        .iter()
        .filter(|file| file.starts_with("src/") && super::has_extension(file, &["rs"]))
        .filter_map(|&file| {
            let text = written(tree, &format!("{}{file}", package.folder()))?;
            Some((file, text))
        })
        .collect()
}

/// The text of a file that is there and written by hand.
fn written(tree: &Tree, path: &str) -> Option<String> {
    let text = tree.read(path)?;
    tree.hand_written(path, &text).then_some(text)
}

/// The tables of a manifest that name dependencies, those of each target too.
fn dependency_tables(manifest: &Table) -> impl Iterator<Item = &Table> {
    let targets = manifest
        .get("target")
        .and_then(Value::as_table)
        .into_iter()
        .flat_map(Table::values)
        .filter_map(Value::as_table);
    std::iter::once(manifest).chain(targets).flat_map(|table| {
        ["dependencies", "dev-dependencies", "build-dependencies"]
            .into_iter()
            .filter_map(|key| table.get(key).and_then(Value::as_table))
    })
}

/// The package that the dependency `key` names: its own `package`, else that of the workspace entry, else the key.
fn package_name<'a>(key: &'a str, value: &'a Value, workspace: Option<&'a Table>) -> &'a str {
    let renamed = |value: &'a Value| value.get("package").and_then(Value::as_str);
    let inherited = || {
        value
            .get("workspace")
            .and_then(Value::as_bool)
            .filter(|&inherits| inherits)
            .and_then(|_| workspace?.get(key))
            .and_then(renamed)
    };
    renamed(value).or_else(inherited).unwrap_or(key)
}

/// What each package depends on: a package of this repository by its folder, another by its name.
fn crate_graph(tree: &Tree, packages: &[Package]) -> Result<Graph, ScanError> {
    let mut workspaces = Vec::new();
    for (dir, manifest) in manifests(tree)? {
        if let Some(table) = manifest
            .get("workspace")
            .and_then(|workspace| workspace.get("dependencies"))
            .and_then(Value::as_table)
        {
            workspaces.push((dir, table.clone()));
        }
    }
    let mut graph = Graph {
        unit: "crate-cycle",
        ..Graph::default()
    };
    for package in packages {
        let workspace = workspaces
            .iter()
            .filter(|(dir, _)| {
                dir == "." || inside(&package.dir, dir).is_some() || *dir == package.dir
            })
            .max_by_key(|(dir, _)| depth(dir))
            .map(|(_, table)| table);
        for (key, value) in dependency_tables(&package.manifest).flatten() {
            let name = package_name(key, value, workspace);
            // Of packages with one name (samples), the nearest, then the shallowest.
            let own = packages
                .iter()
                .filter(|other| other.name == name)
                .min_by_key(|other| {
                    let folders = match other.dir.as_str() {
                        "." => 0,
                        dir => dir.split('/').count(),
                    };
                    (Reverse(shared_folders(&package.dir, &other.dir)), folders)
                });
            graph.deps.push(Dep {
                from: package.dir.clone(),
                to: own.map_or_else(|| name.to_owned(), |other| other.dir.clone()),
                file: format!("{}Cargo.toml", package.folder()),
            });
        }
    }
    Ok(graph)
}

fn shared_folders(a: &str, b: &str) -> usize {
    a.split('/')
        .zip(b.split('/'))
        .take_while(|(a, b)| a == b)
        .count()
}
