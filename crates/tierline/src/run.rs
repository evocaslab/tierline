//! `run`: execute the plan of a tier's gate, one call of the hook runner for each hook, and record what each did.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::Args;
use serde::Serialize;
use tierline_core::budget;
use tierline_core::record::{self, DEFAULT_REF, HookResult, HookRun, Standing};
use tierline_core::run::{PACKAGES_VARIABLE, Plan, Step, plan};
use tierline_core::select::{Mode, Selection};

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of, limit_of};
use crate::ledger;
use crate::limited::{self, Caller, Interrupts};
use crate::output;
use crate::report::{json_line, now};
use crate::select::{self, Program, Stage};
use crate::waits::Waits;

/// The exit code of a run stopped at twice the limit of its tier.
const STOPPED: u8 = 3;

#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a switch of the command line"
)]
pub(crate) struct RunArgs {
    /// The top folder of the checkout.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// The tier that runs: its limit, and the tier of the record.
    #[arg(long)]
    tier: String,
    /// Run only the hooks that the changes since this ref need; the others are deferred.
    #[arg(long, conflicts_with = "full")]
    base: Option<String>,
    /// Run every hook; what happens without --base too.
    #[arg(long)]
    full: bool,
    /// A stage of the gate (repeatable); without it pre-commit and pre-push.
    #[arg(long = "stage", value_enum)]
    stages: Vec<Stage>,
    /// The program that runs a hook.
    #[arg(long, value_enum, default_value_t = Program::Prek)]
    runner: Program,
    /// Run every hook even after one failed.
    #[arg(long)]
    keep_going: bool,
    /// Print the plan as one JSON object and run nothing.
    #[arg(long)]
    dry_run: bool,
    /// Write how the run ended to this file, one JSON object.
    #[arg(long, value_name = "FILE")]
    result: Option<PathBuf>,
    /// Write one JSON line {"id","result","s"} for each hook to this file.
    #[arg(long, value_name = "FILE")]
    hooks_log: Option<PathBuf>,
    /// Run even when the records prove a full pass of this tree.
    #[arg(long)]
    no_carry: bool,
    /// The notes ref of the records.
    #[arg(long = "ref", default_value = DEFAULT_REF, value_parser = ledger::notes_ref)]
    notes: String,
}

#[derive(Serialize)]
struct DryRun<'a> {
    schema_version: u32,
    tier: &'a str,
    base: Option<String>,
    head: Option<String>,
    mode: Mode,
    reason: Option<&'a str>,
    steps: &'a [Step],
    deferred: Option<&'a [String]>,
    would_skip: &'a [String],
}

/// How a run ended.
#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Pass,
    Fail,
    Stopped,
    Carried,
}

#[derive(Serialize)]
struct Summary<'a> {
    schema_version: u32,
    tier: &'a str,
    result: Outcome,
    run_s: f64,
    hooks: &'a [HookRun],
    deferred: Option<&'a [String]>,
    recorded: bool,
}

/// What the steps did.
#[derive(Default)]
struct Ran {
    hooks: Vec<HookRun>,
    failed: Vec<String>,
    stopped: bool,
    count: u64,
}

/// The limit of the tier in seconds, endless for a tier with none, and whether the repo counts load-fair.
fn limit_for(tier: &str, dir: &Path) -> Result<(f64, bool), Failure> {
    if budget::name_of(tier).is_err() {
        return Ok((f64::INFINITY, false));
    }
    let limit = limit_of(tier, dir)?;
    Ok((limit.seconds, limit.load_fair))
}

/// Run the steps in order until one fails (not with `keep_going`) or the run is over twice its limit.
fn execute(args: &RunArgs, steps: &[Step], interrupts: &Interrupts) -> Result<Ran, Failure> {
    let (limit, load_fair) = limit_for(&args.tier, &args.dir)?;
    let waits = Waits::default();
    let mut spent = 0.0;
    let mut ran = Ran::default();
    for step in steps {
        let name = step.hook.clone().unwrap_or_else(|| step.stage.clone());
        let skip = ran.stopped || (!args.keep_going && !ran.failed.is_empty());
        let mut result = HookResult::Skipped;
        let mut seconds = None;
        if !skip {
            let caller = Caller {
                spent: (spent > 0.0).then_some(spent),
                ..Caller::default()
            };
            // removed for a whole hook: an inherited value must not narrow a run recorded as whole
            let packages = (!step.packages.is_empty()).then(|| step.packages.join(" "));
            let done = limited::run(
                &step.command,
                &args.tier,
                limit,
                &caller,
                load_fair,
                &waits,
                &[(PACKAGES_VARIABLE, packages)],
            )?;
            if interrupts.caught() {
                return Err(Failure {
                    message: "interrupted: nothing is recorded".to_owned(),
                    code: 1,
                });
            }
            if done.code == 127 {
                return Err(Failure::usage(format!(
                    "cannot run {}",
                    step.command.join(" ")
                )));
            }
            spent += done.counted;
            ran.count += 1;
            ran.stopped = done.stopped;
            result = if done.code == 0 {
                HookResult::Pass
            } else {
                ran.failed.push(name.clone());
                HookResult::Fail
            };
            seconds = Some(done.wall);
            if done.stopped {
                output::error(&format!(
                    "stopped: over twice the {} time limit of {limit} s, in {}",
                    args.tier,
                    tierline_core::text::printable(&name)
                ));
            }
        }
        if let Some(id) = &step.hook {
            ran.hooks.push(HookRun {
                id: id.clone(),
                result,
                s: seconds,
            });
        }
    }
    Ok(ran)
}

/// Whether the records prove a full pass of `tree` for the tier.
fn proved(disk: &Disk, args: &RunArgs, tree: &str) -> Result<bool, Failure> {
    let text = ledger::lines(disk, &args.notes)?.unwrap_or_default();
    let records = record::parse(&text).records;
    Ok(matches!(
        record::standing(&records, tree, &[&args.tier], now()),
        Standing::Passed(best) if best.deferred.as_ref().is_none_or(Vec::is_empty)
    ))
}

fn summary_file(path: &Path, summary: &Summary<'_>) {
    let written = serde_json::to_string(summary)
        .map_err(std::io::Error::other)
        .and_then(|line| std::fs::write(path, format!("{line}\n")));
    if let Err(error) = written {
        output::error(&format!("warning: {}: {error}", path.display()));
    }
}

fn hooks_log(path: &Path, hooks: &[HookRun]) -> Result<(), Failure> {
    let mut text = String::new();
    for hook in hooks {
        let line =
            serde_json::to_string(hook).map_err(|error| Failure::usage(error.to_string()))?;
        text.push_str(&line);
        text.push('\n');
    }
    std::fs::write(path, text)
        .map_err(|error| Failure::usage(format!("{}: {error}", path.display())))
}

fn dry_run(
    args: &RunArgs,
    found: (Option<String>, Option<String>),
    selection: &Selection,
    plan: &Plan,
) -> Result<ExitCode, Failure> {
    json_line(&DryRun {
        schema_version: SCHEMA_VERSION,
        tier: &args.tier,
        base: found.0,
        head: found.1,
        mode: selection.mode,
        reason: selection.reason.as_deref(),
        steps: &plan.steps,
        deferred: plan.deferred.as_deref(),
        would_skip: &selection.would_skip,
    })?;
    Ok(ExitCode::SUCCESS)
}

/// A skipped hook would be recorded as a pass.
fn no_skip_variable() -> Result<(), Failure> {
    match ["SKIP", "PREK_SKIP"]
        .into_iter()
        .find(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
    {
        Some(name) => Err(Failure::usage(format!(
            "{name} is set: a run records what every hook did, unset it"
        ))),
        None => Ok(()),
    }
}

/// The commit a run is about, as it was before the first hook.
struct Before {
    commit: Option<String>,
    tree: Option<String>,
    clean: bool,
}

impl Before {
    fn of(disk: &Disk) -> Result<Self, Failure> {
        let commit = ledger::object(disk, "HEAD", "commit").ok();
        let tree = commit
            .as_deref()
            .map(|commit| ledger::object(disk, commit, "tree"))
            .transpose()?;
        Ok(Self {
            commit,
            tree,
            clean: ledger::clean(disk)?,
        })
    }
}

/// Say that the records already prove the run, when they do.
fn carried(disk: &Disk, args: &RunArgs, before: &Before) -> Result<bool, Failure> {
    let Some(tree) = &before.tree else {
        return Ok(false);
    };
    if args.no_carry || !before.clean || !proved(disk, args, tree)? {
        return Ok(false);
    }
    output::line(&format!(
        "run {}: carried, the records prove a full pass of tree {tree}",
        args.tier
    ));
    if let Some(path) = &args.result {
        summary_file(
            path,
            &Summary {
                schema_version: SCHEMA_VERSION,
                tier: &args.tier,
                result: Outcome::Carried,
                run_s: 0.0,
                hooks: &[],
                deferred: Some(&[]),
                recorded: false,
            },
        );
    }
    Ok(true)
}

/// Record the run, when it is about the commit: the tree the hooks read has to be the committed one.
fn keep(
    disk: &Disk,
    args: &RunArgs,
    before: &Before,
    deferred: Option<&[String]>,
    ran: &Ran,
    run_s: f64,
) -> Result<bool, Failure> {
    let passed = ran.failed.is_empty() && !ran.stopped;
    let about_commit = before.clean
        && before.commit == ledger::object(disk, "HEAD", "commit").ok()
        && (!passed || ledger::clean(disk)?);
    let (Some(commit), Some(tree), Some(deferred), true) =
        (&before.commit, &before.tree, deferred, about_commit)
    else {
        output::error(
            "note: not recorded: the work tree has changes, HEAD moved or the hooks cannot be named",
        );
        return Ok(false);
    };
    ledger::append(
        disk,
        &args.notes,
        &ledger::Entry {
            commit,
            tree,
            tier: &args.tier,
            result: if passed { "pass" } else { "fail" },
            run_s: Some(run_s),
            machine: None,
            deferred,
            ran: Some(ran.count),
            hooks: (!ran.hooks.is_empty()).then(|| ran.hooks.clone()),
        },
    )?;
    Ok(true)
}

pub(crate) fn run(args: &RunArgs) -> Result<ExitCode, Failure> {
    let disk = select::checkout_at(&args.dir)?;
    ledger::known_tier(&disk, &args.tier)?;
    let file = flow_of(&disk.root)?;
    let files = select::files_of(&disk)?;
    let stages = select::stage_names(&args.stages);
    let chosen = select::choose(
        &disk,
        &file,
        &files,
        args.base.as_deref(),
        &stages,
        args.runner.runner(),
    );
    let plan = plan(
        &chosen.selection,
        files.config.as_deref(),
        &files.all,
        &stages,
        args.runner.runner(),
    );
    if args.dry_run {
        return dry_run(args, (chosen.base, chosen.head), &chosen.selection, &plan);
    }
    no_skip_variable()?;
    let started = Instant::now();
    let before = Before::of(&disk)?;
    if carried(&disk, args, &before)? {
        return Ok(ExitCode::SUCCESS);
    }
    let interrupts = Interrupts::watch()?;
    let ran = execute(args, &plan.steps, &interrupts)?;
    let run_s = started.elapsed().as_secs_f64();
    if let Some(path) = &args.hooks_log {
        hooks_log(path, &ran.hooks)?;
    }
    let recorded = keep(&disk, args, &before, plan.deferred.as_deref(), &ran, run_s)?;
    let (outcome, word, code) = if ran.stopped {
        (Outcome::Stopped, "stopped", STOPPED)
    } else if ran.failed.is_empty() {
        (Outcome::Pass, "pass", 0)
    } else {
        (Outcome::Fail, "fail", 1)
    };
    let failed = if ran.failed.is_empty() {
        String::new()
    } else {
        format!(", failed: {}", ran.failed.join(", "))
    };
    output::line(&tierline_core::text::printable(&format!(
        "run {}: {word}, {} of {} calls in {run_s:.1} s{failed}",
        args.tier,
        ran.count,
        plan.steps.len()
    )));
    if let Some(path) = &args.result {
        summary_file(
            path,
            &Summary {
                schema_version: SCHEMA_VERSION,
                tier: &args.tier,
                result: outcome,
                run_s,
                hooks: &ran.hooks,
                deferred: plan.deferred.as_deref(),
                recorded,
            },
        );
    }
    Ok(ExitCode::from(code))
}
