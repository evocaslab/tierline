//! `select`: ask `git` what a branch touched and let the core name the hooks.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, ValueEnum};
use serde::Serialize;
use tierline_core::check::Checkout;
use tierline_core::select::{self, Change, Request, Runner, Selection, raw_changes};

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of};
use crate::output;

#[derive(Debug, Args)]
pub(crate) struct SelectArgs {
    /// The top folder of the checkout.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// The ref the branch lands on: the changes since its merge base with HEAD count, with the uncommitted ones.
    #[arg(long)]
    base: String,
    /// A stage of the gate (repeatable); without it pre-commit and pre-push.
    #[arg(long = "stage", value_enum)]
    stages: Vec<Stage>,
    /// The program of the printed commands.
    #[arg(long, value_enum, default_value_t = Program::Prek)]
    runner: Program,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Stage {
    PreCommit,
    Manual,
    PrePush,
}

impl Stage {
    const fn name(self) -> &'static str {
        match self {
            Self::PreCommit => "pre-commit",
            Self::Manual => "manual",
            Self::PrePush => "pre-push",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Program {
    Prek,
    PreCommit,
}

#[derive(Serialize)]
struct Answer {
    schema_version: u32,
    /// The merge base.
    base: Option<String>,
    head: Option<String>,
    #[serde(flatten)]
    selection: Selection,
}

/// What `git` says about the branch.
#[derive(Default)]
struct Diff {
    base: Option<String>,
    head: Option<String>,
    changes: Vec<Change>,
}

/// The output of a `git` call, `None` when it fails.
fn git(disk: &Disk, args: &[&str]) -> Option<String> {
    let (code, out) = disk.git(args);
    (code == 0).then_some(out)
}

/// A NUL-separated list.
fn list(output: &str) -> impl Iterator<Item = String> {
    output.split_terminator('\0').map(str::to_owned)
}

fn commit(disk: &Disk, name: &str) -> Option<String> {
    let spec = format!("{name}^{{commit}}");
    git(
        disk,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &spec,
        ],
    )
    .map(|out| out.trim().to_owned())
}

fn changed(disk: &Disk, revisions: &[&str]) -> Option<Vec<Change>> {
    let mut args = vec![
        "diff",
        "--raw",
        "-z",
        "-M",
        "--no-relative",
        "--no-ext-diff",
        "--ignore-submodules=none",
    ];
    args.extend(revisions);
    args.push("--");
    raw_changes(&git(disk, &args)?)
}

/// Fill `diff` from the merge base to the work tree, or say why that cannot be done.
fn read_diff(disk: &Disk, base: &str, untracked: &[String], diff: &mut Diff) -> Result<(), String> {
    let head = commit(disk, "HEAD").ok_or("HEAD has no commit")?;
    diff.head = Some(head.clone());
    let named = commit(disk, base).ok_or_else(|| format!("unknown base: {base}"))?;
    let bases = git(disk, &["merge-base", "--all", &named, &head])
        .ok_or_else(|| format!("no merge base of {base} and HEAD (a shallow clone?)"))?;
    let failed = || "git diff failed".to_owned();
    for found in bases.split_whitespace() {
        diff.base.get_or_insert_with(|| found.to_owned());
        diff.changes
            .extend(changed(disk, &[found, &head]).ok_or_else(failed)?);
    }
    // the hooks read the work tree, so what is not committed yet counts too
    diff.changes
        .extend(changed(disk, &[&head]).ok_or_else(failed)?);
    diff.changes
        .extend(untracked.iter().map(|path| Change::file(path)));
    Ok(())
}

/// `dir` as the top of a checkout.
fn checkout_at(dir: &Path) -> Result<Disk, Failure> {
    let usage = || {
        Failure::usage(format!(
            "{} is not the top folder of a git checkout",
            dir.display()
        ))
    };
    let disk = Disk {
        root: dir.canonicalize().map_err(|_| usage())?,
    };
    let top = git(&disk, &["rev-parse", "--show-toplevel"]).ok_or_else(usage)?;
    let top = Path::new(top.trim_end_matches('\n')).canonicalize();
    if top.is_ok_and(|top| top == disk.root) {
        Ok(disk)
    } else {
        Err(usage())
    }
}

pub(crate) fn select(args: &SelectArgs) -> Result<ExitCode, Failure> {
    let disk = checkout_at(&args.dir)?;
    let file = flow_of(&disk.root)?;
    let ls = |options: &[&str]| {
        let args = [&["ls-files", "-z"], options].concat();
        git(&disk, &args).ok_or_else(|| Failure::usage("git ls-files failed"))
    };
    let untracked: Vec<String> = list(&ls(&["--others", "--exclude-standard"])?).collect();
    let mut files: Vec<String> = list(&ls(&[])?).collect();
    files.extend(untracked.iter().cloned());

    let mut diff = Diff::default();
    let full = read_diff(&disk, &args.base, &untracked, &mut diff).err();
    let config = [".pre-commit-config.yaml", ".pre-commit-config.yml"]
        .into_iter()
        .find(|path| disk.is_file(path))
        .and_then(|path| disk.read(path));
    let asked: &[Stage] = if args.stages.is_empty() {
        &[Stage::PreCommit, Stage::PrePush]
    } else {
        &args.stages
    };
    let mut stages: Vec<&str> = Vec::new();
    for stage in asked {
        if !stages.contains(&stage.name()) {
            stages.push(stage.name());
        }
    }
    let selection = select::select(&Request {
        config: config.as_deref(),
        files: &files,
        changes: &diff.changes,
        full,
        full_on: &file.full_on,
        stages: &stages,
        runner: match args.runner {
            Program::Prek => Runner::Prek,
            Program::PreCommit => Runner::PreCommit,
        },
    });
    let answer = Answer {
        schema_version: SCHEMA_VERSION,
        base: diff.base,
        head: diff.head,
        selection,
    };
    let line = serde_json::to_string(&answer).map_err(|error| Failure::usage(error.to_string()))?;
    output::line(&line);
    Ok(ExitCode::SUCCESS)
}
