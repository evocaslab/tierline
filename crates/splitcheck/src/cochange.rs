//! Files that are edited together across module borders, from the history. A report, never a verdict.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::{ScanError, Tree, adapters};

/// Two files that change together.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pair {
    /// One file.
    pub a: String,
    /// The other, after it in the order of names.
    pub b: String,
    /// The commits that changed both.
    pub together: u32,
    /// `together` of the commits that changed either.
    pub share: f64,
    /// The rank: `share` times the shared commits, a commit of `n` files counting `1 / (n - 1)`, so that a sweeping
    /// commit says little about any one pair.
    pub score: f64,
}

/// The module of a file: its top-level module in a Rust `src`, else its folder.
fn module(path: &str) -> &str {
    if let Some(at) = path
        .match_indices("src/")
        .map(|(at, _)| at)
        .next()
        .filter(|_| adapters::has_extension(path, &["rs"]))
        && let Some((_, inside)) = path.split_at_checked(at + "src/".len())
    {
        let top = inside
            .split_once('/')
            .map_or_else(|| inside.trim_end_matches(".rs"), |(top, _)| top);
        return path.get(..at + "src/".len() + top.len()).unwrap_or(path);
    }
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// Tests are meant to change with their code.
fn is_test(path: &str) -> bool {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    folders
        .split('/')
        .any(|folder| folder == "tests" || folder == "__tests__")
        || name.starts_with("test_")
        || name.contains(".test.")
        || name.contains(".spec.")
}

/// Every cross-module pair of source files that changed together more than once, the strongest first.
///
/// # Errors
///
/// When `git log` cannot be read.
pub fn co_change(tree: &Tree) -> Result<Vec<Pair>, ScanError> {
    let history = tree.history()?;
    let source: BTreeSet<&str> = tree
        .files()
        .iter()
        .map(String::as_str)
        .filter(|path| {
            adapters::all()
                .iter()
                .any(|language| adapters::has_extension(path, language.extensions()))
                && !is_test(path)
        })
        // read last: of source files only, for their first lines and attributes
        .filter(|path| {
            tree.read(path)
                .is_some_and(|text| tree.hand_written(path, &text))
        })
        .collect();
    let mut changes: BTreeMap<&str, u32> = BTreeMap::new();
    let mut shared: BTreeMap<(&str, &str), (u32, f64)> = BTreeMap::new();
    for commit in history.split('\0') {
        let files: BTreeSet<&str> = commit
            .lines()
            .filter_map(|line| source.get(line).copied())
            .collect();
        let others = u32::try_from(files.len().saturating_sub(1)).unwrap_or(u32::MAX);
        for (index, &a) in files.iter().enumerate() {
            *changes.entry(a).or_default() += 1;
            for &b in files.iter().skip(index + 1) {
                if module(a) != module(b) {
                    let pair = shared.entry((a, b)).or_default();
                    pair.0 += 1;
                    pair.1 += f64::from(others).recip();
                }
            }
        }
    }
    let mut pairs: Vec<Pair> = shared
        .into_iter()
        .filter(|&(_, (together, _))| together > 1)
        .map(|((a, b), (together, weight))| {
            let either =
                changes.get(a).copied().unwrap_or(0) + changes.get(b).copied().unwrap_or(0);
            let share = f64::from(together) / f64::from(either - together);
            Pair {
                a: a.to_owned(),
                b: b.to_owned(),
                together,
                share,
                score: share * weight,
            }
        })
        .collect();
    pairs.sort_by(|x, y| {
        y.score
            .total_cmp(&x.score)
            .then_with(|| (&x.a, &x.b).cmp(&(&y.a, &y.b)))
    });
    Ok(pairs)
}
