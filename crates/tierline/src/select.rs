//! `select`: ask `git` what a branch touched and let the core name the hooks.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, ValueEnum};
use serde::Serialize;
use tierline_core::check::Checkout;
use tierline_core::flow::FlowFile;
use tierline_core::order::Ranking;
use tierline_core::record::DEFAULT_REF;
use tierline_core::run;
use tierline_core::select::{
    self, Change, Manifest, Mode, Request, Runner, Selection, raw_changes,
};

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of};
use crate::ledger;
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
    /// Only report what the zones would skip, whatever `[select] mode` says.
    #[arg(long)]
    shadow: bool,
    /// The order of the printed commands.
    #[arg(long, value_enum, default_value_t = Order::Config)]
    order: Order,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Order {
    Config,
    FailFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Stage {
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
pub(crate) enum Program {
    Prek,
    PreCommit,
}

impl Program {
    pub(crate) const fn runner(self) -> Runner {
        match self {
            Self::Prek => Runner::Prek,
            Self::PreCommit => Runner::PreCommit,
        }
    }
}

#[derive(Serialize)]
struct Answer {
    schema_version: u32,
    /// The merge base.
    base: Option<String>,
    head: Option<String>,
    #[serde(flatten)]
    selection: Selection,
    /// The zone map that only reported; absent without one, when it skipped or when the run is full.
    #[serde(skip_serializing_if = "Option::is_none")]
    zones_map: Option<String>,
}

/// The map of zones that judged this selection without skipping anything: what a record keeps as evidence.
pub(crate) fn shadow_map(file: &FlowFile, selection: &Selection) -> Option<String> {
    let asked =
        selection.mode == Mode::Selective && !file.zones.enforce && !file.zones.zones.is_empty();
    asked.then(|| file.zones.map_id(&file.full_on))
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

/// The files of a checkout that the hooks are read from and judged by.
pub(crate) struct Files {
    /// Tracked and untracked, not the ignored ones.
    pub all: Vec<String>,
    pub untracked: Vec<String>,
    /// The text of the root hook config.
    pub config: Option<String>,
}

pub(crate) fn files_of(disk: &Disk) -> Result<Files, Failure> {
    let ls = |options: &[&str]| {
        let args = [&["ls-files", "-z"], options].concat();
        git(disk, &args).ok_or_else(|| Failure::usage("git ls-files failed"))
    };
    let untracked: Vec<String> = list(&ls(&["--others", "--exclude-standard"])?).collect();
    let mut all: Vec<String> = list(&ls(&[])?).collect();
    all.extend(untracked.iter().cloned());
    let config = [".pre-commit-config.yaml", ".pre-commit-config.yml"]
        .into_iter()
        .find(|path| disk.is_file(path))
        .and_then(|path| disk.read(path));
    Ok(Files {
        all,
        untracked,
        config,
    })
}

/// The `Cargo.toml` files among `files` that can be read.
fn manifests_of(disk: &Disk, files: &[String]) -> Vec<Manifest> {
    files
        .iter()
        .filter(|path| path.rsplit('/').next() == Some("Cargo.toml"))
        .filter_map(|path| {
            Some(Manifest {
                path: path.clone(),
                text: disk.read(path)?,
            })
        })
        .collect()
}

/// The asked stages once each, in the asked order; without one, pre-commit and pre-push.
pub(crate) fn stage_names(asked: &[Stage]) -> Vec<&'static str> {
    let asked: &[Stage] = if asked.is_empty() {
        &[Stage::PreCommit, Stage::PrePush]
    } else {
        asked
    };
    let mut names: Vec<&str> = Vec::new();
    for stage in asked {
        if !names.contains(&stage.name()) {
            names.push(stage.name());
        }
    }
    names
}

/// `dir` as the top of a checkout.
pub(crate) fn checkout_at(dir: &Path) -> Result<Disk, Failure> {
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

/// A selection and the commits it is about.
pub(crate) struct Chosen {
    /// The merge base.
    pub base: Option<String>,
    pub head: Option<String>,
    pub selection: Selection,
}

/// The hooks that the changes since `base` need; without a base every hook.
pub(crate) fn choose(
    disk: &Disk,
    file: &FlowFile,
    files: &Files,
    base: Option<&str>,
    stages: &[&str],
    runner: Runner,
) -> Chosen {
    let mut diff = Diff::default();
    let full = match base {
        Some(base) => read_diff(disk, base, &files.untracked, &mut diff).err(),
        None => Some("no base: every hook runs".to_owned()),
    };
    let manifests = if file.narrow.is_empty() {
        Vec::new()
    } else {
        manifests_of(disk, &files.all)
    };
    let base_config = if full.is_none() {
        diff.base.as_deref().and_then(|merge_base| {
            let changed_config = diff.changes.iter().find(|change| {
                change.path == ".pre-commit-config.yaml" || change.path == ".pre-commit-config.yml"
            })?;
            let spec = format!("{merge_base}:{}", changed_config.path);
            git(disk, &["show", &spec])
        })
    } else {
        None
    };
    let selection = select::select(&Request {
        config: files.config.as_deref(),
        base_config: base_config.as_deref(),
        files: &files.all,
        changes: &diff.changes,
        full,
        full_on: &file.full_on,
        zones: &file.zones,
        narrow: &file.narrow,
        manifests: &manifests,
        stages,
        runner,
    });
    Chosen {
        base: diff.base,
        head: diff.head,
        selection,
    }
}

/// One command for each hook, fail-first; a runner keeps its own order inside one command.
fn reorder(
    selection: &mut Selection,
    files: &Files,
    stages: &[&str],
    runner: Runner,
    ranking: &Ranking,
) {
    if ranking.is_empty() {
        return;
    }
    let mut plan = run::plan(
        selection,
        files.config.as_deref(),
        &files.all,
        stages,
        runner,
    );
    if plan.steps.iter().all(|step| step.hook.is_some()) {
        plan.fail_first(ranking);
        selection.command = plan.steps.into_iter().map(|step| step.command).collect();
    }
}

pub(crate) fn select(args: &SelectArgs) -> Result<ExitCode, Failure> {
    let disk = checkout_at(&args.dir)?;
    let mut file = flow_of(&disk.root)?;
    let files = files_of(&disk)?;

    file.zones.enforce &= !args.shadow;
    let chosen = choose(
        &disk,
        &file,
        &files,
        Some(&args.base),
        &stage_names(&args.stages),
        args.runner.runner(),
    );
    let mut chosen = chosen;
    if args.order == Order::FailFirst {
        let ranking = ledger::ranking(&disk, DEFAULT_REF)?;
        let stages = stage_names(&args.stages);
        reorder(
            &mut chosen.selection,
            &files,
            &stages,
            args.runner.runner(),
            &ranking,
        );
    }
    let answer = Answer {
        schema_version: SCHEMA_VERSION,
        base: chosen.base,
        head: chosen.head,
        zones_map: shadow_map(&file, &chosen.selection),
        selection: chosen.selection,
    };
    let line = serde_json::to_string(&answer).map_err(|error| Failure::usage(error.to_string()))?;
    output::line(&line);
    Ok(ExitCode::SUCCESS)
}
