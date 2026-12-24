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

/// What the worktrees of the repository hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holds {
    /// The branches checked out, or being rebased or bisected, in any worktree.
    pub branches: Vec<String>,
    /// The worktree folders that are not there now: removed by hand, or on a disk that is not mounted.
    pub away: Vec<String>,
}

/// What the worktrees hold. Rebases and bisects are read from the git folders, so a worktree whose own folder is away
/// still holds its branch.
///
/// # Errors
///
/// When `git` cannot list the worktrees, or a record of one is there and cannot be read.
pub fn worktree_holds(checkout: &dyn Checkout) -> Result<Holds, String> {
    let ask = |args: &[&str]| {
        let (code, out) = checkout.git(args);
        if code == 0 {
            Ok(out)
        } else {
            Err(format!("`git {}` failed (exit {code})", args.join(" ")))
        }
    };
    let list = ask(&["worktree", "list", "--porcelain"])?;
    let mut branches: Vec<String> = list
        .lines()
        .filter_map(|line| line.strip_prefix("branch refs/heads/"))
        .map(str::to_owned)
        .collect();
    let away = list
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .filter(|folder| !checkout.is_dir(folder))
        .map(str::to_owned)
        .collect();
    let answer = ask(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let common = answer.trim_end_matches(['\r', '\n']);
    let linked = format!("{common}/worktrees");
    let advice = "repair it, or remove that worktree with `git worktree remove`";
    let names = checkout
        .folders_in(&linked)
        .map_err(|error| format!("{linked} cannot be read ({error}): {advice}"))?;
    let folders = names.iter().map(|name| format!("{linked}/{name}"));
    for folder in std::iter::once(common.to_owned()).chain(folders) {
        for record in HOLDS {
            let path = format!("{folder}/{record}");
            let Some(read) = checkout.read_strict(&path) else {
                continue;
            };
            let text =
                read.map_err(|error| format!("{path} cannot be read ({error}): {advice}"))?;
            branches.extend(held_in(&text));
        }
    }
    branches.sort_unstable();
    branches.dedup();
    Ok(Holds { branches, away })
}

/// The branches a record of a rebase or bisect names. `update-refs` also holds commit ids, and a rebase of a detached
/// `HEAD` says so in words.
fn held_in(text: &str) -> impl Iterator<Item = String> + '_ {
    let id = |line: &str| line.len() >= 40 && line.bytes().all(|b| b.is_ascii_hexdigit());
    text.lines()
        .filter(move |line| !line.is_empty() && *line != "detached HEAD" && !id(line))
        .map(|line| line.strip_prefix("refs/heads/").unwrap_or(line).to_owned())
}

/// The commit a revision names.
pub(super) fn commit(checkout: &dyn Checkout, revision: &str) -> Option<String> {
    let spec = format!("{revision}^{{commit}}");
    let (code, out) = checkout.git(&["rev-parse", "--verify", "-q", "--end-of-options", &spec]);
    (code == 0).then(|| out.trim_end().to_owned())
}

/// Whether the ref is there. Only exit 1 says it is not; a call that failed says nothing.
fn exists(checkout: &dyn Checkout, full_ref: &str) -> Result<bool, String> {
    let args = ["show-ref", "--verify", "-q", "--", full_ref];
    match checkout.git(&args).0 {
        0 => Ok(true),
        1 => Ok(false),
        code => Err(format!("`git {}` failed (exit {code})", args.join(" "))),
    }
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
fn reference(checkout: &dyn Checkout, name: &str, default: &str) -> Result<Vec<Finding>, String> {
    let local = format!("refs/heads/{name}");
    let remote = format!("refs/remotes/origin/{name}");
    // `origin/HEAD` is the default branch, never what a caller means by `HEAD`.
    let has_local = name != "HEAD" && exists(checkout, &local)?;
    let has_remote = name != "HEAD" && exists(checkout, &remote)?;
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
            return Ok(vec![Finding::fail(
                RULE,
                format!("{name}: not a commit or branch known here"),
            )]);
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
        findings.push(match worktree_holds(checkout) {
            Ok(held) if held.branches.iter().any(|branch| branch == name) => {
                note(format!("{name}: a worktree is still on this branch"))
            }
            Ok(_) => note(format!("{name}: local branch still exists")),
            Err(why) => note(format!("{name}: local branch still exists; {why}")),
        });
    }
    if has_remote {
        findings.push(note(format!("{name}: remote branch still exists")));
    }
    Ok(findings)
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
///
/// # Errors
///
/// When `git` cannot say whether a branch of one of the names is there.
pub fn judge(
    checkout: &dyn Checkout,
    default: &str,
    names: &[String],
) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    for name in names {
        findings.extend(reference(checkout, name, default)?);
    }
    findings.extend(primary(checkout, default));
    Ok(findings)
}
