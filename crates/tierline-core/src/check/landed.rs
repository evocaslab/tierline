//! `landed`: did the work really reach origin's default branch, and is the primary checkout level with it.
//!
//! As in `proof`, what cannot be read is never a pass. The caller fetches first: these answers are about the refs the
//! clone has.

use super::{Checkout, Finding, State};

const RULE: &str = "landed";

/// The default branch of `origin`, `main` when the clone does not say.
pub(super) fn default_branch(checkout: &dyn Checkout) -> String {
    let (code, out) = checkout.git(&[
        "symbolic-ref",
        "--quiet",
        "--short",
        "refs/remotes/origin/HEAD",
    ]);
    let name = out.trim_end();
    let name = name.strip_prefix("origin/").unwrap_or(name);
    if code == 0 && !name.is_empty() {
        name.to_owned()
    } else {
        "main".to_owned()
    }
}

/// The branches checked out in any worktree; `None` when `git` cannot list them.
pub(super) fn worktree_branches(checkout: &dyn Checkout) -> Option<Vec<String>> {
    let (code, out) = checkout.git(&["worktree", "list", "--porcelain"]);
    (code == 0).then(|| {
        out.lines()
            .filter_map(|line| line.strip_prefix("branch refs/heads/"))
            .map(str::to_owned)
            .collect()
    })
}

/// The commit a revision names.
fn commit(checkout: &dyn Checkout, revision: &str) -> Option<String> {
    let spec = format!("{revision}^{{commit}}");
    let (code, out) = checkout.git(&["rev-parse", "--verify", "-q", "--end-of-options", &spec]);
    (code == 0).then(|| out.trim_end().to_owned())
}

fn exists(checkout: &dyn Checkout, full_ref: &str) -> bool {
    checkout
        .git(&["show-ref", "--verify", "-q", "--", full_ref])
        .0
        == 0
}

/// A note: shown, and it fails nothing.
fn note(message: String) -> Finding {
    Finding::new(RULE, State::NotApplicable, message)
}

fn verdict(holds: bool, yes: String, no: String) -> Finding {
    if holds {
        Finding::ok(RULE, yes)
    } else {
        Finding::fail(RULE, no)
    }
}

/// The answers about one commit or branch.
fn reference(checkout: &dyn Checkout, name: &str, default: &str) -> Vec<Finding> {
    let Some(sha) = commit(checkout, name) else {
        return vec![Finding::fail(
            RULE,
            format!("{name}: not a commit or branch known here"),
        )];
    };
    let upstream = format!("refs/remotes/origin/{default}");
    let ancestor = checkout
        .git(&["merge-base", "--is-ancestor", &sha, &upstream])
        .0
        == 0;
    let mut findings = vec![verdict(
        ancestor,
        format!("{name}: ancestor of origin/{default}"),
        format!("{name}: NOT an ancestor of origin/{default}"),
    )];
    if exists(checkout, &format!("refs/heads/{name}")) {
        findings.push(match worktree_branches(checkout) {
            Some(held) if held.iter().any(|branch| branch == name) => {
                note(format!("{name}: a worktree is still on this branch"))
            }
            Some(_) => note(format!("{name}: local branch still exists")),
            None => note(format!(
                "{name}: local branch still exists; worktrees cannot be listed"
            )),
        });
    }
    if exists(checkout, &format!("refs/remotes/origin/{name}")) {
        findings.push(note(format!("{name}: remote branch still exists")));
    }
    findings
}

/// The answers about the primary checkout: the folder that holds the common git folder.
fn primary(checkout: &dyn Checkout, default: &str) -> Vec<Finding> {
    let (code, out) = checkout.git(&["rev-parse", "--path-format=absolute", "--git-common-dir"]);
    let folder = std::path::Path::new(out.trim_end_matches(['\r', '\n']))
        .parent()
        .and_then(std::path::Path::to_str)
        .filter(|folder| code == 0 && !folder.is_empty());
    let Some(folder) = folder else {
        return vec![Finding::fail(RULE, "the primary checkout cannot be found")];
    };
    let read = |args: &[&str]| {
        let mut all = vec!["-C", folder];
        all.extend_from_slice(args);
        let (code, out) = checkout.git(&all);
        (code == 0).then(|| out.trim_end().to_owned())
    };
    let branch = match read(&["rev-parse", "--abbrev-ref", "HEAD"]) {
        Some(branch) => verdict(
            branch == default,
            format!("primary checkout is on {default}"),
            format!("primary checkout is on {branch}, not {default}"),
        ),
        None => Finding::fail(RULE, "the branch of the primary checkout cannot be read"),
    };
    let tracked = match read(&["status", "--porcelain", "--untracked-files=no"]) {
        Some(changes) => verdict(
            changes.is_empty(),
            "primary checkout has no tracked changes".to_owned(),
            "primary checkout has uncommitted tracked changes".to_owned(),
        ),
        None => Finding::fail(RULE, "the changes of the primary checkout cannot be read"),
    };
    let head = read(&["rev-parse", "--verify", "-q", "HEAD"]);
    let upstream = commit(checkout, &format!("refs/remotes/origin/{default}"));
    let level = verdict(
        head.is_some() && head == upstream,
        format!("{default} is level with origin/{default}"),
        format!("{default} differs from origin/{default} (ahead or behind)"),
    );
    vec![branch, tracked, level]
}

/// The answers for each of `names`, then those about the primary checkout. A note has the state `NotApplicable`.
#[must_use]
pub fn judge(checkout: &dyn Checkout, names: &[String]) -> Vec<Finding> {
    let default = default_branch(checkout);
    let mut findings: Vec<Finding> = names
        .iter()
        .flat_map(|name| reference(checkout, name, &default))
        .collect();
    findings.extend(primary(checkout, &default));
    findings
}
