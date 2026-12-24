//! `landed` and `branches`: fetch, ask core, then print or delete. They run `git fetch` and `git push` against
//! `origin`; `git` does the network, the tool has no client of its own.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use tierline_core::check::branches::{self, Tip};
use tierline_core::check::{Checkout as _, State, landed};
use tierline_core::text::printable;

use crate::checkout::{self, Disk, Refused};
use crate::commands::Failure;
use crate::output;
use crate::report::folder;

/// Process command lines that mean a gate is running.
const GATES: &str = r"q-check|gate\.sh|heavy-lock\.sh";

#[derive(Debug, Args)]
pub(crate) struct LandedArgs {
    /// The commits or branches that should have landed.
    #[arg(required = true, value_name = "COMMIT_OR_BRANCH")]
    names: Vec<String>,
    /// A checkout or worktree of the repository.
    #[arg(long, default_value = ".")]
    dir: PathBuf,
    /// Judge by the refs the clone has, without `git fetch origin`.
    #[arg(long)]
    no_fetch: bool,
}

#[derive(Debug, Args)]
pub(crate) struct BranchesArgs {
    /// A checkout or worktree of the repository.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// Delete the merged branches, locally and on origin.
    #[arg(long)]
    delete: bool,
    /// Only report, which is the default.
    #[arg(long, conflicts_with = "delete")]
    dry_run: bool,
    /// Judge by the refs the clone has, without `git fetch --prune origin`; never with --delete.
    #[arg(long, conflicts_with = "delete")]
    no_fetch: bool,
}

fn disk(dir: &Path) -> Result<Disk, Failure> {
    let disk = Disk { root: folder(dir)? };
    if disk.git(&["rev-parse", "--git-dir"]).0 != 0 {
        return Err(Failure::usage(format!(
            "{} is not in a git repository",
            dir.display()
        )));
    }
    Ok(disk)
}

/// What `git` said, indented under the line that reports the failure.
fn said(refused: &Refused) -> String {
    let indented: Vec<String> = refused
        .said
        .iter()
        .map(|line| format!("\n  {}", printable(line)))
        .collect();
    indented.concat()
}

fn must(disk: &Disk, args: &[&str]) -> Result<String, Failure> {
    disk.git_action(args).map_err(|refused| {
        Failure::usage(format!(
            "`git {}` failed (exit {}){}",
            args.join(" "),
            refused.code,
            said(&refused)
        ))
    })
}

/// The default branch `origin` has now; only without the network, the one this clone last heard of.
fn default_of(disk: &Disk, network: bool) -> Result<String, Failure> {
    if network {
        let answer = must(disk, &["ls-remote", "--symref", "origin", "HEAD"])?;
        return landed::remote_default(&answer).ok_or_else(|| {
            Failure::usage(
                "origin names no default branch: its HEAD is detached or points at no branch. \
                 Set HEAD on the remote, or look without the network with --no-fetch",
            )
        });
    }
    Ok(landed::default_branch(disk))
}

/// The gate processes of this machine, without this one. Nothing where `pgrep` is not there.
fn running_gates(root: &Path) -> Vec<String> {
    let args: [OsString; 2] = ["-af".into(), GATES.into()];
    let own = std::process::id().to_string();
    let (_, out) = checkout::run(Path::new("pgrep"), &args, root);
    out.lines()
        .filter(|line| line.split(' ').next() != Some(own.as_str()) && !line.contains("pgrep"))
        .map(|line| printable(&line.chars().take(140).collect::<String>()))
        .collect()
}

pub(crate) fn landed(args: &LandedArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.dir)?;
    if args.no_fetch {
        output::line("note  origin not fetched: judged as of the last fetch");
    } else {
        must(&disk, &["fetch", "-q", "origin"])?;
    }
    let default = default_of(&disk, !args.no_fetch)?;
    let findings = landed::judge(&disk, &default, &args.names).map_err(Failure::usage)?;
    for finding in &findings {
        let mark = match finding.state {
            State::Ok => "ok    ",
            State::NotApplicable => "note  ",
            State::Fail | State::Unknown => "FAIL  ",
        };
        output::line(&format!("{mark}{}", finding.message));
    }
    let gates = running_gates(&disk.root);
    if !gates.is_empty() {
        output::line("note  gate processes still running (not necessarily yours):");
        for line in gates {
            output::line(&format!("      {line}"));
        }
    }
    let good = findings
        .iter()
        .all(|f| matches!(f.state, State::Ok | State::NotApplicable));
    Ok(ExitCode::from(u8::from(!good)))
}

/// Run one deletion, or say what it would be. `false` when `git` refused it.
fn delete(disk: &Disk, really: bool, shown: &str, args: &[&str]) -> bool {
    if !really {
        output::line(&format!("would run: git {shown}"));
        return true;
    }
    let done = disk.git_action(args);
    if let Err(refused) = &done {
        let code = refused.code;
        output::line(&format!(
            "FAILED (exit {code}, kept): git {shown}{}",
            said(refused)
        ));
    }
    done.is_ok()
}

/// Delete a merged local branch, only while it is at the commit judged and no worktree holds it.
fn delete_local(disk: &Disk, really: bool, tip: &Tip) -> bool {
    let full = format!("refs/heads/{}", tip.name);
    let shown = format!("update-ref --no-deref -d {full} {}", tip.sha);
    // Asked again: a worktree may have taken the branch since it was judged.
    let held = really
        && !landed::worktree_holds(disk).is_ok_and(|held| !held.branches.contains(&tip.name));
    if held {
        output::line(&format!("FAILED (a worktree holds it, kept): git {shown}"));
        return false;
    }
    let command = ["update-ref", "--no-deref", "-d", &full, &tip.sha];
    let done = delete(disk, really, &shown, &command);
    if done && really {
        // As `git branch -D` does; a branch without settings has no section to remove.
        let section = format!("branch.{}", tip.name);
        drop(disk.git_action(&["config", "--remove-section", &section]));
        output::line(&format!("Deleted {} (was {})", tip.name, tip.sha));
    }
    done
}

pub(crate) fn branches(args: &BranchesArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.dir)?;
    if !args.no_fetch {
        must(&disk, &["fetch", "--quiet", "--prune", "origin"])?;
    }
    let default = default_of(&disk, !args.no_fetch)?;
    let plan = branches::plan(&disk, &default).map_err(Failure::usage)?;
    let mut refused = false;
    output::line(&format!("Merged into origin/{}:", plan.default));
    for tip in &plan.local {
        refused |= !delete_local(&disk, args.delete, tip);
    }
    for tip in &plan.remote {
        let shown = format!("push --quiet origin --delete {}", tip.name);
        // Only when origin's branch is still the commit judged: a push since the fetch keeps it.
        let lease = format!("--force-with-lease=refs/heads/{}:{}", tip.name, tip.sha);
        let gone = format!(":refs/heads/{}", tip.name);
        let command = ["push", "--quiet", &lease, "origin", &gone];
        if delete(&disk, args.delete, &shown, &command) {
            if args.delete {
                output::line(&format!("Deleted origin/{}", tip.name));
            }
        } else {
            refused = true;
        }
    }
    output::line("Not merged (kept; delete by hand once abandoned):");
    for line in &plan.unmerged {
        output::line(&printable(line));
    }
    if !plan.at_tip.is_empty() {
        output::line(&format!(
            "At the tip of origin/{}, no commits of their own (kept):",
            plan.default
        ));
        for name in &plan.at_tip {
            output::line(&format!("  {}", printable(name)));
        }
    }
    output::line("Checked out, rebased or bisected in worktrees (kept):");
    for name in &plan.in_worktrees {
        output::line(&format!("  {}", printable(name)));
    }
    if !plan.away.is_empty() {
        output::line(
            "Worktree folders that are away (their branches are kept; `git worktree unlock` and `git worktree prune` \
             forget one for good):",
        );
        for folder in &plan.away {
            output::line(&format!("  {}", printable(folder)));
        }
    }
    if !args.delete {
        output::line("Dry run: nothing was deleted. `tierline branches --delete` deletes.");
    }
    Ok(ExitCode::from(u8::from(refused)))
}
