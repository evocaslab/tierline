//! `gitlanded`: `landed` and `branches` fetch, judge, then print or delete. They run `git fetch` and `git push`
//! against `origin`; `git` does the network, the program has no client of its own.

mod branches;
mod landed;
mod limit;
mod repo;
mod text;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use crate::branches::Tip;
use crate::landed::State;
use crate::repo::{Refused, Repo};
use crate::text::printable;

/// Did a branch land on origin, and which merged agent branches can go. Uses the network through `git`.
#[derive(Debug, Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Did the work land? Fetch origin, then check each commit or branch and the primary checkout; exit 1 on a failure.
    Landed(LandedArgs),
    /// List merged agent branches (feat/ fix/ chore/ docs/); delete them only with --delete.
    Branches(BranchesArgs),
}

/// Why the program stops with exit 2: wrong input, or `git` could not be asked.
#[derive(Debug)]
struct Failure(String);

/// Process command lines that mean a gate is running.
const GATES: &str = r"q-check|gate\.sh|heavy-lock\.sh";

#[derive(Debug, Args)]
struct LandedArgs {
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
struct BranchesArgs {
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

fn disk(dir: &Path) -> Result<Repo, Failure> {
    let root = dir
        .canonicalize()
        .ok()
        .filter(|dir| dir.is_dir())
        .ok_or_else(|| Failure(format!("{} is not a folder", dir.display())))?;
    let disk = Repo { root };
    if disk.git(&["rev-parse", "--git-dir"]).0 != 0 {
        return Err(Failure(format!(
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

fn must(disk: &Repo, args: &[&str]) -> Result<String, Failure> {
    disk.git_action(args).map_err(|refused| {
        Failure(format!(
            "`git {}` failed (exit {}){}",
            args.join(" "),
            refused.code,
            said(&refused)
        ))
    })
}

/// The default branch `origin` has now; only without the network, the one this clone last heard of.
fn default_of(disk: &Repo, network: bool) -> Result<String, Failure> {
    if network {
        let answer = must(disk, &["ls-remote", "--symref", "origin", "HEAD"])?;
        return landed::remote_default(&answer).ok_or_else(|| {
            Failure(
                "origin names no default branch: its HEAD is detached or points at no branch. \
                 Set HEAD on the remote, or look without the network with --no-fetch"
                    .to_owned(),
            )
        });
    }
    Ok(landed::default_branch(disk))
}

/// The gate processes of this machine, without this one. Nothing where `pgrep` is not there.
fn running_gates(root: &Path) -> Vec<String> {
    let args: [OsString; 2] = ["-af".into(), GATES.into()];
    let own = std::process::id().to_string();
    let (_, out) = repo::run("pgrep", &args, root);
    out.lines()
        .filter(|line| line.split(' ').next() != Some(own.as_str()) && !line.contains("pgrep"))
        .map(|line| printable(&line.chars().take(140).collect::<String>()))
        .collect()
}

fn landed(args: &LandedArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.dir)?;
    if args.no_fetch {
        text::line("note  origin not fetched: judged as of the last fetch");
    } else {
        must(&disk, &["fetch", "-q", "origin"])?;
    }
    let default = default_of(&disk, !args.no_fetch)?;
    let findings = landed::judge(&disk, &default, &args.names).map_err(Failure)?;
    for finding in &findings {
        let mark = match finding.state {
            State::Ok => "ok    ",
            State::Note => "note  ",
            State::Fail => "FAIL  ",
        };
        text::line(&format!("{mark}{}", finding.message));
    }
    let gates = running_gates(&disk.root);
    if !gates.is_empty() {
        text::line("note  gate processes still running (not necessarily yours):");
        for line in gates {
            text::line(&format!("      {line}"));
        }
    }
    let good = findings.iter().all(|f| f.state != State::Fail);
    Ok(ExitCode::from(u8::from(!good)))
}

/// Run one deletion, or say what it would be. `false` when `git` refused it.
fn delete(disk: &Repo, really: bool, shown: &str, args: &[&str]) -> bool {
    if !really {
        text::line(&format!("would run: git {shown}"));
        return true;
    }
    let done = disk.git_action(args);
    if let Err(refused) = &done {
        let code = refused.code;
        text::line(&format!(
            "FAILED (exit {code}, kept): git {shown}{}",
            said(refused)
        ));
    }
    done.is_ok()
}

/// Delete a merged local branch, only while it is at the commit judged and no worktree holds it.
fn delete_local(disk: &Repo, really: bool, tip: &Tip) -> bool {
    let full = format!("refs/heads/{}", tip.name);
    let shown = format!("update-ref --no-deref -d {full} {}", tip.sha);
    // Asked again: a worktree may have taken the branch since it was judged.
    let held = really
        && !landed::worktree_holds(disk).is_ok_and(|held| !held.branches.contains(&tip.name));
    if held {
        text::line(&format!("FAILED (a worktree holds it, kept): git {shown}"));
        return false;
    }
    let command = ["update-ref", "--no-deref", "-d", &full, &tip.sha];
    let done = delete(disk, really, &shown, &command);
    if done && really {
        // As `git branch -D` does; a branch without settings has no section to remove.
        let section = format!("branch.{}", tip.name);
        drop(disk.git_action(&["config", "--remove-section", &section]));
        text::line(&format!("Deleted {} (was {})", tip.name, tip.sha));
    }
    done
}

fn delete_merged(args: &BranchesArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.dir)?;
    if !args.no_fetch {
        must(&disk, &["fetch", "--quiet", "--prune", "origin"])?;
    }
    let default = default_of(&disk, !args.no_fetch)?;
    let plan = branches::plan(&disk, &default).map_err(Failure)?;
    let mut refused = false;
    text::line(&format!("Merged into origin/{}:", plan.default));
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
                text::line(&format!("Deleted origin/{}", tip.name));
            }
        } else {
            refused = true;
        }
    }
    text::line("Not merged (kept; delete by hand once abandoned):");
    for line in &plan.unmerged {
        text::line(&printable(line));
    }
    if !plan.at_tip.is_empty() {
        text::line(&format!(
            "At the tip of origin/{}, no commits of their own (kept):",
            plan.default
        ));
        for name in &plan.at_tip {
            text::line(&format!("  {}", printable(name)));
        }
    }
    text::line("Checked out, rebased or bisected in worktrees (kept):");
    for name in &plan.in_worktrees {
        text::line(&format!("  {}", printable(name)));
    }
    if !plan.away.is_empty() {
        text::line(
            "Worktree folders that are away (their branches are kept; `git worktree unlock` and `git worktree prune` \
             forget one for good):",
        );
        for folder in &plan.away {
            text::line(&format!("  {}", printable(folder)));
        }
    }
    if !args.delete {
        text::line("Dry run: nothing was deleted. `gitlanded branches --delete` deletes.");
    }
    Ok(ExitCode::from(u8::from(refused)))
}

fn main() -> ExitCode {
    let done = match Cli::parse().command {
        Command::Landed(args) => landed(&args),
        Command::Branches(args) => delete_merged(&args),
    };
    done.unwrap_or_else(|Failure(message)| {
        // A message may quote a path or what `git` said; its own line breaks stay.
        let lines: Vec<String> = message.lines().map(printable).collect();
        text::error(&format!("gitlanded: {}", lines.join("\n")));
        ExitCode::from(2)
    })
}
