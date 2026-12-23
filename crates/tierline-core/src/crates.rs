//! `crates`: per cargo package of a checkout, its source size, its integration-test binaries and the cycles between
//! its top-level modules (what blocks splitting it into crates).

mod graph;

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use toml::{Table, Value};

use crate::check::Checkout;
use crate::flow::CrateLimits;

/// Lines in a package's `src` over which it is too big to rebuild quickly.
pub const MAX_SRC_LINES: u64 = 30_000;
/// Integration-test binaries of a package: each one links the whole crate graph again.
pub const MAX_TEST_BINARIES: u64 = 1;

/// The limits of one run: what the caller gives over `dev-flow.toml`, per field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Limits {
    /// `[crates]`: the limits of every package.
    pub all: CrateLimits,
    /// `[crates.limit."<package>"]`: another limit for one package, over `all`.
    pub package: BTreeMap<String, CrateLimits>,
}

/// One package's numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CrateReport {
    /// The package name.
    pub name: String,
    /// Its folder, `.` at the root.
    pub dir: String,
    /// Lines of the `.rs` files under `src/`.
    pub src_lines: u64,
    /// Integration-test binaries.
    pub test_binaries: u64,
    /// Groups of top-level modules that use each other, each sorted, the largest first.
    pub cycles: Vec<Vec<String>>,
    /// The uses inside those groups, as `from -> to (file)`.
    pub cycle_edges: Vec<String>,
    /// Files that are not parsed: their uses are not in the module graph.
    pub unparsed: Vec<String>,
    /// The limits that are broken, one sentence each with the fix.
    pub breaches: Vec<String>,
}

struct Package {
    name: String,
    dir: String,
    manifest: Table,
}

/// The report of every package of the checkout, in folder order.
///
/// # Errors
///
/// When `git` cannot list the files, or a `Cargo.toml` cannot be parsed: a size that cannot be read is never a pass.
pub fn report(checkout: &dyn Checkout, limits: &Limits) -> Result<Vec<CrateReport>, String> {
    let files = listed(checkout)?;
    let packages = packages(checkout, &files)?;
    // The deepest package folder that holds a file owns it, so the longest folders are tried first.
    let mut owners: Vec<usize> = (0..packages.len()).collect();
    owners.sort_by_key(|&index| std::cmp::Reverse(packages[index].dir.len()));
    let mut owned: Vec<Vec<&str>> = vec![Vec::new(); packages.len()];
    for file in files.iter().filter(|file| is_rust(file)) {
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
        .map(|(package, files)| one(checkout, package, &files, limits))
        .collect())
}

fn is_rust(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|extension| extension == "rs")
}

/// The tracked and the untracked but not ignored files.
fn listed(checkout: &dyn Checkout) -> Result<BTreeSet<String>, String> {
    let (code, out) = checkout.git(&[
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ]);
    if code != 0 {
        return Err(format!("git ls-files failed with exit code {code}"));
    }
    Ok(out
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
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
fn packages(checkout: &dyn Checkout, files: &BTreeSet<String>) -> Result<Vec<Package>, String> {
    let mut found = Vec::new();
    for path in files {
        let dir = match path.strip_suffix("Cargo.toml") {
            Some("") => ".",
            Some(folder) => match folder.strip_suffix('/') {
                Some(folder) => folder,
                None => continue,
            },
            None => continue,
        };
        // A tracked file that is deleted in the tree.
        let Some(text) = checkout.read(path) else {
            continue;
        };
        let manifest: Table = text
            .parse()
            .map_err(|error: toml::de::Error| format!("{path}: {}", error.message()))?;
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
    found.sort_by(|a, b| a.dir.cmp(&b.dir));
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
                rest.split_once('/')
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

fn one(checkout: &dyn Checkout, package: &Package, files: &[&str], limits: &Limits) -> CrateReport {
    let sources: Vec<(&str, String)> = files
        .iter()
        .filter(|file| file.starts_with("src/"))
        .filter_map(|&file| {
            let path = if package.dir == "." {
                file.to_owned()
            } else {
                format!("{}/{file}", package.dir)
            };
            checkout.read(&path).map(|text| (file, text))
        })
        .collect();
    let modules = graph::modules(&sources);
    let mut report = CrateReport {
        name: package.name.clone(),
        dir: package.dir.clone(),
        src_lines: sources
            .iter()
            .map(|(_, text)| text.lines().count() as u64)
            .sum(),
        test_binaries: test_binaries(package, files),
        cycles: modules.cycles,
        cycle_edges: modules.cycle_edges,
        unparsed: modules.unparsed,
        breaches: Vec::new(),
    };
    report.breaches = breaches(&report, limits);
    report
}

fn breaches(report: &CrateReport, limits: &Limits) -> Vec<String> {
    let own = limits.package.get(&report.name);
    let pick =
        |field: fn(&CrateLimits) -> Option<u64>| own.and_then(field).or_else(|| field(&limits.all));
    let mut found = Vec::new();
    let lines = pick(|l| l.max_src_lines).unwrap_or(MAX_SRC_LINES);
    if report.src_lines > lines {
        found.push(format!(
            "{} lines in src, limit {lines}: split the crate",
            report.src_lines
        ));
    }
    let tests = pick(|l| l.max_test_binaries).unwrap_or(MAX_TEST_BINARIES);
    if report.test_binaries > tests {
        found.push(format!(
            "{} test binaries, limit {tests}: keep one, tests/it/main.rs with a module per file",
            report.test_binaries
        ));
    }
    if let Some(limit) = pick(|l| l.max_cycle_modules) {
        let largest = report.cycles.first().map_or(0, |cycle| cycle.len() as u64);
        if largest > limit {
            found.push(format!(
                "{largest} modules in one cycle, limit {limit}: break a use between them"
            ));
        }
        if !report.unparsed.is_empty() {
            found.push(format!(
                "cycles unknown, {} files not parsed: {}",
                report.unparsed.len(),
                report.unparsed.join(", ")
            ));
        }
    }
    found
}

#[cfg(test)]
mod tests;
