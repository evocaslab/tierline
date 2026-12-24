//! `branches`: which agent branches are merged and safe to delete. It only reads; the caller fetches and deletes.

use super::Checkout;
use super::landed::{Holds, commit, worktree_holds};

/// Only branches with these prefixes are ever deleted.
const PREFIXES: [&str; 4] = ["feat/", "fix/", "chore/", "docs/"];

/// A branch and the commit it was judged at: a deletion must not take a later one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tip {
    /// The name without `refs/heads/` or `origin/`.
    pub name: String,
    /// The full commit id.
    pub sha: String,
}

/// What may be deleted and what is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branches {
    /// The default branch of `origin`.
    pub default: String,
    /// Merged local agent branches that no worktree holds.
    pub local: Vec<Tip>,
    /// Merged agent branches of `origin` that no worktree holds.
    pub remote: Vec<Tip>,
    /// One line for each branch that is not merged: last commit day and name.
    pub unmerged: Vec<String>,
    /// The branches a worktree holds: checked out, or being rebased or bisected there.
    pub in_worktrees: Vec<String>,
    /// The worktree folders that are not there now.
    pub away: Vec<String>,
    /// Agent branches at the tip of the default branch: kept, they may be newly started.
    pub at_tip: Vec<String>,
}

fn output(checkout: &dyn Checkout, args: &[&str]) -> Result<String, String> {
    let (code, out) = checkout.git(args);
    if code == 0 {
        Ok(out)
    } else {
        Err(format!("`git {}` failed (exit {code})", args.join(" ")))
    }
}

/// The merged agent branches under `space`, its first `strip` parts left out of their names. Those at the commit
/// `tip` are named in `at_tip` instead, `shown` before each.
fn merged(
    checkout: &dyn Checkout,
    upstream: &str,
    space: &str,
    strip: u8,
    keep: &[String],
    (tip, shown, at_tip): (&str, &str, &mut Vec<String>),
) -> Result<Vec<Tip>, String> {
    let merged = format!("--merged={upstream}");
    let format = format!("--format=%(objectname) %(refname:lstrip={strip})");
    let out = output(checkout, &["for-each-ref", &merged, &format, space])?;
    Ok(out
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(_, name)| PREFIXES.iter().any(|prefix| name.starts_with(prefix)))
        .filter(|(_, name)| !keep.iter().any(|kept| kept == name))
        .filter(|(sha, name)| {
            let fresh = *sha == tip;
            if fresh {
                at_tip.push(format!("{shown}{name}"));
            }
            !fresh
        })
        .map(|(sha, name)| Tip {
            name: name.to_owned(),
            sha: sha.to_owned(),
        })
        .collect())
}

/// Judge every branch of the clone against `origin`'s default branch, named `default`.
///
/// # Errors
///
/// When the worktrees or the branches cannot be read: then nothing is known to be safe.
pub fn plan(checkout: &dyn Checkout, default: &str) -> Result<Branches, String> {
    let default = default.to_owned();
    let upstream = format!("refs/remotes/origin/{default}");
    let Holds {
        branches: in_worktrees,
        away,
    } = worktree_holds(checkout)?;
    let mut keep = in_worktrees.clone();
    keep.push(default.clone());
    let tip =
        commit(checkout, &upstream).ok_or_else(|| format!("`{upstream}` is not known here"))?;
    let mut at_tip = Vec::new();
    let local = merged(
        checkout,
        &upstream,
        "refs/heads",
        2,
        &keep,
        (&tip, "", &mut at_tip),
    )?;
    let remote = merged(
        checkout,
        &upstream,
        "refs/remotes/origin",
        3,
        &keep,
        (&tip, "origin/", &mut at_tip),
    )?;
    let unmerged = output(
        checkout,
        &[
            "for-each-ref",
            &format!("--no-merged={upstream}"),
            "--sort=committerdate",
            "--format=  %(committerdate:short)  %(refname:short)",
            "refs/heads",
            "refs/remotes/origin",
        ],
    )?;
    Ok(Branches {
        default,
        local,
        remote,
        unmerged: unmerged.lines().map(str::to_owned).collect(),
        in_worktrees,
        away,
        at_tip,
    })
}
