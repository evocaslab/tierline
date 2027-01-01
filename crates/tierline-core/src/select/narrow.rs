//! `[select.narrow]`: the workspace packages a change in a cargo workspace can reach.
//!
//! The graph comes from the `Cargo.toml` texts alone (no `cargo metadata`, no network). Every doubt leaves the hook
//! whole: a path outside a member, a build script, a symlink, a manifest or a member pattern that is not understood.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use toml::{Table, Value};

use super::{Change, Request, zones};

/// The tables of a manifest that name dependencies.
const DEPENDENCY_TABLES: [&str; 5] = [
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
    "dev_dependencies",
    "build_dependencies",
];

/// A file of the checkout named `Cargo.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Relative to the repo root.
    pub path: String,
    /// The text of the file.
    pub text: String,
}

/// A hook of `[select.narrow] cargo` and the packages it needs to look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Narrowed {
    /// The hook id.
    pub id: String,
    /// `--package` arguments for the hook's cargo command.
    pub args: Vec<String>,
}

/// A package and the folders its path dependencies are in.
#[derive(Debug)]
struct Package {
    name: String,
    /// `package.build`, from the repo root.
    build: Option<String>,
    needs: Vec<String>,
}

#[derive(Debug)]
struct Workspace {
    /// The folder of every manifest of the checkout; the root is empty.
    folders: BTreeSet<String>,
    /// The members and what they depend on by path, by folder.
    packages: BTreeMap<String, Package>,
    /// The folders whose files a change may be narrowed to.
    members: BTreeSet<String>,
}

/// `relative` from the folder `base`, `None` when it leaves the repo or is absolute.
fn join(base: &str, relative: &str) -> Option<String> {
    if relative.starts_with('/') || relative.contains(['\\', ':']) {
        return None;
    }
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// One path segment against a pattern of `*` and `?`.
fn segment(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((&'*', rest)) => {
            (0..=text.len()).any(|at| segment(rest, text.get(at..).unwrap_or(&[])))
        }
        Some((&first, rest)) => text
            .split_first()
            .is_some_and(|(&next, more)| (first == '?' || first == next) && segment(rest, more)),
    }
}

/// Whether the `members` pattern names the folder.
fn names(pattern: &str, folder: &str) -> bool {
    let chars = |text: &str| text.chars().collect::<Vec<char>>();
    let pattern: Vec<&str> = pattern.split('/').collect();
    let folder: Vec<&str> = folder.split('/').collect();
    pattern.len() == folder.len()
        && pattern
            .iter()
            .zip(folder)
            .all(|(one, part)| segment(&chars(one), &chars(part)))
}

fn strings(value: Option<&Value>) -> Option<Vec<&str>> {
    value.map_or_else(
        || Some(Vec::new()),
        |value| value.as_array()?.iter().map(Value::as_str).collect(),
    )
}

/// The folders of the path dependencies in one table of dependencies.
fn path_dependencies(
    table: Option<&Value>,
    folder: &str,
    shared: Option<&Table>,
    out: &mut Vec<String>,
) -> Option<()> {
    let Some(table) = table else {
        return Some(());
    };
    for (key, entry) in table.as_table()? {
        let inherited = entry.get("workspace").and_then(Value::as_bool) == Some(true);
        let (entry, base) = if inherited {
            (shared?.get(key)?, "")
        } else {
            (entry, folder)
        };
        if let Some(path) = entry.get("path") {
            let path = path.as_str()?;
            if path.starts_with('/') {
                return None;
            }
            // a path out of the repo holds nothing a change of the repo can touch
            out.extend(join(base, path));
        }
    }
    Some(())
}

fn package(data: &Table, folder: &str, shared: Option<&Table>) -> Option<Package> {
    let header = data.get("package")?;
    let name = header.get("name")?.as_str()?.to_owned();
    let build = header
        .get("build")
        .and_then(Value::as_str)
        .and_then(|path| join(folder, path));
    let mut needs = Vec::new();
    let targets = data.get("target").and_then(Value::as_table);
    let sections = std::iter::once(data).chain(
        targets
            .into_iter()
            .flat_map(Table::values)
            .filter_map(Value::as_table),
    );
    for section in sections {
        for key in DEPENDENCY_TABLES {
            path_dependencies(section.get(key), folder, shared, &mut needs)?;
        }
    }
    Some(Package { name, build, needs })
}

/// The workspace of the root manifest, `None` when there is none or a part of it is not understood.
fn workspace(manifests: &[Manifest]) -> Option<Workspace> {
    let texts: BTreeMap<String, &str> = manifests
        .iter()
        .filter_map(|manifest| {
            let folder = manifest.path.strip_suffix("Cargo.toml")?;
            Some((
                folder.trim_end_matches('/').to_owned(),
                manifest.text.as_str(),
            ))
        })
        .collect();
    let root: Table = texts.get("")?.parse().ok()?;
    // these point a dependency by name somewhere else
    if root.contains_key("patch") || root.contains_key("replace") {
        return None;
    }
    let header = root.get("workspace")?.as_table()?;
    let shared = header.get("dependencies").and_then(Value::as_table);
    let listed = strings(header.get("members"))?;
    if listed
        .iter()
        .any(|one| one.contains(['[', '{']) || one.contains("**"))
    {
        return None;
    }
    let listed: Vec<&str> = listed
        .into_iter()
        .map(|one| one.trim_start_matches("./").trim_end_matches('/'))
        .collect();
    let excluded: Vec<String> = strings(header.get("exclude"))?
        .into_iter()
        .filter_map(|one| join("", one))
        .collect();
    let is_excluded = |folder: &str| {
        !listed.contains(&folder)
            && excluded.iter().any(|one| {
                folder
                    .strip_prefix(one.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
    };
    let mut queue: Vec<(String, bool)> = texts
        .keys()
        .filter(|folder| !folder.is_empty())
        .filter(|folder| listed.iter().any(|one| names(one, folder)) && !is_excluded(folder))
        .map(|folder| (folder.clone(), true))
        .collect();
    // each with whether cargo reads it as a member
    // the root package owns no path: what is not in a member's folder is not narrowed
    if root.contains_key("package") {
        queue.push((String::new(), true));
    }
    let mut packages = BTreeMap::new();
    let mut members = BTreeSet::new();
    let mut seen = BTreeSet::new();
    while let Some((folder, member)) = queue.pop() {
        if member && !folder.is_empty() {
            members.insert(folder.clone());
        }
        // read again when it turns out to be a member, for its dependencies are then members too
        if !seen.insert((folder.clone(), member)) {
            continue;
        }
        let data: Table = texts.get(&folder)?.parse().ok()?;
        let found = package(&data, &folder, shared)?;
        // a path dependency of a member is a member too, unless excluded
        queue.extend(
            found
                .needs
                .iter()
                .map(|need| (need.clone(), member && !is_excluded(need))),
        );
        packages.insert(folder, found);
    }
    Some(Workspace {
        folders: texts.into_keys().collect(),
        packages,
        members,
    })
}

impl Workspace {
    /// The member whose folder is the closest one above `path` with a manifest.
    fn owner(&self, path: &str) -> Option<&str> {
        let mut folder = path;
        while let Some((above, _)) = folder.rsplit_once('/') {
            if let Some(found) = self.folders.get(above) {
                return self.members.get(found).map(String::as_str);
            }
            folder = above;
        }
        None
    }

    /// The names of the members that are changed or depend on a changed one.
    fn affected(&self, changes: &[&Change]) -> Option<BTreeSet<&str>> {
        let mut found: BTreeSet<&str> = BTreeSet::new();
        for change in changes {
            let owner = self.owner(&change.path)?;
            // a package may name a build script in another folder
            let built = self
                .packages
                .values()
                .any(|package| package.build.as_deref() == Some(&change.path));
            if change.symlink || built || change.path.rsplit('/').next() == Some("build.rs") {
                return None;
            }
            found.insert(owner);
        }
        loop {
            let dependents: Vec<&str> = self
                .packages
                .iter()
                .filter(|(folder, package)| {
                    !found.contains(folder.as_str())
                        && package
                            .needs
                            .iter()
                            .any(|need| found.contains(need.as_str()))
                })
                .map(|(folder, _)| folder.as_str())
                .collect();
            if dependents.is_empty() {
                break;
            }
            found.extend(dependents);
        }
        Some(
            found
                .into_iter()
                // the root package owns no path, yet it can depend on a changed member
                .filter(|folder| folder.is_empty() || self.members.contains(*folder))
                .filter_map(|folder| self.packages.get(folder))
                .map(|package| package.name.as_str())
                .collect(),
        )
    }
}

/// The narrowed hooks among the ids that run; a hook that is not listed here runs whole.
pub(super) fn narrowed<'a>(
    request: &Request<'_>,
    running: impl Iterator<Item = &'a str>,
) -> Vec<Narrowed> {
    let asked: Vec<&str> = running
        .filter(|id| request.narrow.iter().any(|one| one == id))
        .collect();
    if asked.is_empty() {
        return Vec::new();
    }
    let Some(workspace) = workspace(request.manifests) else {
        return Vec::new();
    };
    asked
        .into_iter()
        .filter_map(|id| {
            let changes: Vec<&Change> = request
                .changes
                .iter()
                .filter(|change| !zones::unconcerned(request, id, change))
                .collect();
            let names = workspace.affected(&changes)?;
            let args: Vec<String> = names
                .into_iter()
                .flat_map(|name| ["--package".to_owned(), name.to_owned()])
                .collect();
            (!args.is_empty()).then(|| Narrowed {
                id: id.to_owned(),
                args,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
