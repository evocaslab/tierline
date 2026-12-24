//! `landed`: did the work really reach origin's default branch, and is the primary checkout level with it.
//!
//! As in `proof`, what cannot be read is never a pass. The caller fetches first: these answers are about the refs the
//! clone has.

use super::{Checkout, Finding, State};

const RULE: &str = "landed";

/// Files of a git folder that name the branches a rebase or a bisect holds while `HEAD` is detached.
const HOLDS: [&str; 4] = [
    "rebase-merge/head-name",
    "rebase-merge/update-refs",
    "rebase-apply/head-name",
    "BISECT_START",
];

/// The default branch in the answer of `git ls-remote --symref <remote> HEAD`.
#[must_use]
pub fn remote_default(answer: &str) -> Option<String> {
    answer
        .lines()
        .filter_map(|line| line.strip_prefix("ref: refs/heads/"))
        .filter_map(|line| line.split('\t').next())
        .find(|name| !name.is_empty())
        .map(str::to_owned)
}

/// The default branch the clone last heard of from `origin`, `main` when it does not say. A rename on `origin` does
/// not change it: ask `origin` when the network is at hand.
#[must_use]
pub fn default_branch(checkout: &dyn Checkout) -> String {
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

/// The branches a worktree holds: checked out, or being rebased or bisected there. `None` when that cannot be
/// read for every worktree.
#[must_use]
pub fn worktree_branches(checkout: &dyn Checkout) -> Option<Vec<String>> {
    let (code, out) = checkout.git(&["worktree", "list", "--porcelain"]);
    if code != 0 {
        return None;
    }
    let mut held = Vec::new();
    for record in out.split("\n\n") {
        let branch = |line: &str| line.strip_prefix("branch refs/heads/").map(str::to_owned);
        held.extend(record.lines().filter_map(branch));
        let folder = record
            .lines()
            .find_map(|line| line.strip_prefix("worktree "));
        // A prunable worktree has no folder left to ask.
        let gone = record.lines().any(|line| line.starts_with("prunable"));
        if let Some(folder) = folder.filter(|_| !gone) {
            held.extend(detached_holds(checkout, folder)?);
        }
    }
    held.sort_unstable();
    held.dedup();
    Some(held)
}

/// The branches a rebase or bisect in the worktree `folder` holds.
fn detached_holds(checkout: &dyn Checkout, folder: &str) -> Option<Vec<String>> {
    let mut args = vec!["-C", folder, "rev-parse", "--path-format=absolute"];
    for name in HOLDS {
        args.extend(["--git-path", name]);
    }
    let (code, out) = checkout.git(&args);
    if code != 0 {
        return None;
    }
    let mut held = Vec::new();
    for text in out.lines().filter_map(|path| checkout.read(path)) {
        // `update-refs` also holds commit ids, and a rebase of a detached `HEAD` says so in words.
        let id = |line: &str| line.len() >= 40 && line.bytes().all(|b| b.is_ascii_hexdigit());
        held.extend(
            text.lines()
                .filter(|line| !line.is_empty() && *line != "detached HEAD" && !id(line))
                .map(|line| line.strip_prefix("refs/heads/").unwrap_or(line).to_owned()),
        );
    }
    Some(held)
}

/// The commit a revision names.
pub(super) fn commit(checkout: &dyn Checkout, revision: &str) -> Option<String> {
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

/// The answers about one commit or branch. A branch name is judged as the local branch and as `origin`'s, each by its
/// full name: a bare one would also resolve to a tag, or to the local branch only.
fn reference(checkout: &dyn Checkout, name: &str, default: &str) -> Vec<Finding> {
    let local = format!("refs/heads/{name}");
    let remote = format!("refs/remotes/origin/{name}");
    // `origin/HEAD` is the default branch, never what a caller means by `HEAD`.
    let has_local = name != "HEAD" && exists(checkout, &local);
    let has_remote = name != "HEAD" && exists(checkout, &remote);
    let mut judged = Vec::new();
    if has_local {
        judged.push(local.as_str());
    }
    if has_remote {
        judged.push(remote.as_str());
    }
    let is_branch = !judged.is_empty();
    if !is_branch {
        judged.push(name);
    }
    let upstream = format!("refs/remotes/origin/{default}");
    let mut findings = Vec::new();
    for revision in judged {
        let Some(sha) = commit(checkout, revision) else {
            return vec![Finding::fail(
                RULE,
                format!("{name}: not a commit or branch known here"),
            )];
        };
        let ancestor = ["merge-base", "--is-ancestor", &sha, &upstream];
        if checkout.git(&ancestor).0 != 0 {
            let which = if is_branch {
                format!(" ({revision})")
            } else {
                String::new()
            };
            findings.push(Finding::fail(
                RULE,
                format!("{name}: NOT an ancestor of origin/{default}{which}"),
            ));
        }
    }
    if findings.is_empty() {
        findings.push(Finding::ok(
            RULE,
            format!("{name}: ancestor of origin/{default}"),
        ));
    }
    if has_local {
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
    if has_remote {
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

/// The answers for each of `names` against `origin`'s branch `default`, then those about the primary checkout. A
/// note has the state `NotApplicable`.
#[must_use]
pub fn judge(checkout: &dyn Checkout, default: &str, names: &[String]) -> Vec<Finding> {
    let mut findings: Vec<Finding> = names
        .iter()
        .flat_map(|name| reference(checkout, name, default))
        .collect();
    findings.extend(primary(checkout, default));
    findings
}
