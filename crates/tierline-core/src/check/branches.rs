//! `branches`: which agent branches are merged and safe to delete. It only reads; the caller fetches and deletes.

use super::Checkout;
use super::landed::{default_branch, worktree_branches};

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
    /// The branches checked out in a worktree.
    pub in_worktrees: Vec<String>,
}

fn output(checkout: &dyn Checkout, args: &[&str]) -> Result<String, String> {
    let (code, out) = checkout.git(args);
    if code == 0 {
        Ok(out)
    } else {
        Err(format!("`git {}` failed (exit {code})", args.join(" ")))
    }
}

/// The merged agent branches under `space`, its first `strip` parts left out of their names.
fn merged(
    checkout: &dyn Checkout,
    upstream: &str,
    space: &str,
    strip: u8,
    keep: &[String],
) -> Result<Vec<Tip>, String> {
    let merged = format!("--merged={upstream}");
    let format = format!("--format=%(objectname) %(refname:lstrip={strip})");
    let out = output(checkout, &["for-each-ref", &merged, &format, space])?;
    Ok(out
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(_, name)| PREFIXES.iter().any(|prefix| name.starts_with(prefix)))
        .filter(|(_, name)| !keep.iter().any(|kept| kept == name))
        .map(|(sha, name)| Tip {
            name: name.to_owned(),
            sha: sha.to_owned(),
        })
        .collect())
}

/// Judge every branch of the clone against `origin`'s default branch.
///
/// # Errors
///
/// When `git` cannot list the worktrees or the branches: then nothing is known to be safe.
pub fn plan(checkout: &dyn Checkout) -> Result<Branches, String> {
    let default = default_branch(checkout);
    let upstream = format!("refs/remotes/origin/{default}");
    let in_worktrees = worktree_branches(checkout).ok_or("the worktrees cannot be listed")?;
    let mut keep = in_worktrees.clone();
    keep.push(default.clone());
    let local = merged(checkout, &upstream, "refs/heads", 2, &keep)?;
    let remote = merged(checkout, &upstream, "refs/remotes/origin", 3, &keep)?;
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
    })
}
