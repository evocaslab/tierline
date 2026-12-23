//! Rust: per Cargo package its source lines, its integration-test binaries and the cycles between its top-level modules.

use std::collections::BTreeSet;

use toml::{Table, Value};

use super::{Language, graph};
use crate::{Config, Finding, ScanError, Tree};

pub(super) struct Rust;

struct Package {
    name: String,
    dir: String,
    manifest: Table,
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
        // The deepest package folder that holds a file owns it, so the longest folders are tried first.
        let mut owners: Vec<usize> = (0..packages.len()).collect();
        owners.sort_by_key(|&index| std::cmp::Reverse(packages[index].dir.len()));
        let mut owned: Vec<Vec<&str>> = vec![Vec::new(); packages.len()];
        for file in tree.files() {
            if let Some((index, rest)) = owners
                .iter()
                .find_map(|&index| inside(file, &packages[index].dir).map(|rest| (index, rest)))
            {
                owned[index].push(rest);
            }
        }
        Ok(packages
            .iter()
            .zip(owned)
            .flat_map(|(package, files)| one(tree, config, package, &files))
            .collect())
    }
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
        // A tracked file that is deleted in the tree.
        let Some(text) = tree.read(path) else {
            continue;
        };
        let manifest: Table = text.parse().map_err(|error: toml::de::Error| {
            ScanError::Manifest(format!("{path}: {}", error.message()))
        })?;
        let name = manifest
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str);
        if let Some(name) = name {
            found.push(Package {
                name: name.to_owned(),
                dir: dir.to_owned(),
                manifest,
            });
        }
    }
    Ok(found)
}

/// The integration-test binaries: what cargo discovers in `tests/`, and the other `[[test]]` paths.
fn test_binaries(package: &Package, files: &[&str]) -> u64 {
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
    let sources: Vec<(&str, String)> = files
        .iter()
        .filter(|file| file.starts_with("src/") && super::has_extension(file, &["rs"]))
        .filter_map(|&file| {
            let path = if package.dir == "." {
                file.to_owned()
            } else {
                format!("{}/{file}", package.dir)
            };
            tree.read(&path).map(|text| (file, text))
        })
        .collect();
    let finding = |unit, measure, limit, detail| Finding {
        unit,
        path: package.dir.clone(),
        measure,
        limit,
        detail,
    };
    let mut found = Vec::new();
    let lines: u64 = sources
        .iter()
        .map(|(_, text)| text.lines().count() as u64)
        .sum();
    let limit = config.package_lines(&package.name);
    if lines > limit {
        found.push(finding("package", lines, limit, String::new()));
    }
    let binaries = test_binaries(package, files);
    let limit = config.test_binaries(&package.name);
    if binaries > limit {
        found.push(finding("test-binaries", binaries, limit, String::new()));
    }
    if let Some(limit) = config.cycle_modules(&package.name) {
        let modules = graph::modules(&sources);
        let largest = modules.cycles.first().map_or(0, |cycle| cycle.len() as u64);
        if largest > limit {
            found.push(finding(
                "cycle",
                largest,
                limit,
                modules.cycle_edges.join(", "),
            ));
        }
        if !modules.unparsed.is_empty() {
            found.push(finding(
                "unparsed",
                modules.unparsed.len() as u64,
                0,
                modules.unparsed.join(", "),
            ));
        }
    }
    found
}
