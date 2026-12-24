//! `landed` and `branches`: fetch, ask core, then print or delete. They run `git fetch` and `git push` against
//! `origin`; `git` does the network, the tool has no client of its own.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use tierline_core::check::{Checkout as _, State, branches, landed};
use tierline_core::text::printable;

use crate::checkout::{self, Disk};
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
    /// Delete the merged branches, locally and on origin, and prune stale worktree records.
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

fn must(disk: &Disk, args: &[&str]) -> Result<(), Failure> {
    let (code, _) = disk.git(args);
    if code == 0 {
        Ok(())
    } else {
        Err(Failure::usage(format!(
            "`git {}` failed (exit {code})",
            args.join(" ")
        )))
    }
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
    let findings = landed::judge(&disk, &args.names);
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
    let (code, _) = disk.git(args);
    if code != 0 {
        output::line(&format!("FAILED (exit {code}, kept): git {shown}"));
    }
    code == 0
}

pub(crate) fn branches(args: &BranchesArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.dir)?;
    if !args.no_fetch {
        must(&disk, &["fetch", "--quiet", "--prune", "origin"])?;
    }
    if args.delete {
        must(&disk, &["worktree", "prune"])?;
    } else {
        output::line("would run: git worktree prune");
    }
    let plan = branches::plan(&disk).map_err(Failure::usage)?;
    let mut refused = false;
    output::line(&format!("Merged into origin/{}:", plan.default));
    for tip in &plan.local {
        // `branch -D` itself refuses a branch a worktree holds, a rebase or bisect there included.
        let shown = format!("branch --delete --force {}", tip.name);
        let command = ["branch", "--delete", "--force", "--", &tip.name];
        refused |= !delete(&disk, args.delete, &shown, &command);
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
    output::line("Checked out in worktrees (kept):");
    for name in &plan.in_worktrees {
        output::line(&format!("  {}", printable(name)));
    }
    if !args.delete {
        output::line("Dry run: nothing was deleted. `tierline branches --delete` deletes.");
    }
    Ok(ExitCode::from(u8::from(refused)))
}
