//! `run`: execute the plan of a tier's gate, one call of the hook runner for each hook, and record what each did.
//! With shards, the calls of each shard run one after another and the shards side by side.

use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use clap::Args;
use serde::Serialize;
use tierline_core::budget;
use tierline_core::check::Checkout as _;
use tierline_core::flow::FlowFile;
use tierline_core::record::{self, DEFAULT_REF, HookResult, HookRun, Shadow, Standing};
use tierline_core::run::{Lane, PACKAGES_VARIABLE, Plan, Sharding, Step, lanes, plan};
use tierline_core::select::{Mode, Selection};
use tierline_core::shard::times_from_records;

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of, limit_of};
use crate::fix;
use crate::ledger;
use crate::limited::{self, Caller, Interrupts};
use crate::locks::{Holder, Locks};
use crate::output;
use crate::report::{json_line, now};
use crate::select::{self, Files, Order, Program, Stage};
use crate::tail::Capture;
use crate::waits::Waits;

/// The exit code of a run stopped at twice the limit of its tier.
const STOPPED: u8 = 3;

#[derive(Debug, Clone, Args)]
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
    /// Split the hooks into N shards that run side by side.
    #[arg(long, value_name = "N", conflicts_with = "budget")]
    shards: Option<NonZeroUsize>,
    /// Split the hooks into the fewest shards that fit in S seconds.
    #[arg(long, value_name = "S", value_parser = crate::shard::budget_seconds)]
    budget: Option<f64>,
    /// The order of the hooks.
    #[arg(long, value_enum, default_value_t = Order::FailFirst)]
    order: Order,
    /// Run every hook even after one failed.
    #[arg(long)]
    keep_going: bool,
    /// Run declared safe `[fix]` commands for the tier before checks (no-op if none); also rerun any hook
    /// that fails and rewrote files, passing if it then passes clean. Hooks run one after another, so no shards.
    #[arg(long, conflicts_with_all = ["shards", "budget"])]
    fix: bool,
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
    /// With --shards or --budget: what runs side by side.
    #[serde(skip_serializing_if = "Option::is_none")]
    shards: Option<&'a [Lane]>,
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
    /// With --fix: the paths the hooks rewrote.
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    fixed: &'a [String],
}

/// What the steps did.
#[derive(Default)]
struct Ran {
    hooks: Vec<HookRun>,
    failed: Vec<String>,
    fixed: BTreeSet<String>,
    stopped: bool,
    count: u64,
    /// The seconds spent waiting for a lock.
    waited_s: f64,
}

/// The limit of the tier in seconds, endless for a tier with none, and whether the repo counts load-fair.
fn limit_for(tier: &str, dir: &Path) -> Result<(f64, bool), Failure> {
    if budget::name_of(tier).is_err() {
        return Ok((f64::INFINITY, false));
    }
    let limit = limit_of(tier, dir)?;
    Ok((limit.seconds, limit.load_fair))
}

/// What every shard of a run shares.
struct Gate<'a> {
    args: &'a RunArgs,
    disk: &'a Disk,
    interrupts: &'a Interrupts,
    limit: f64,
    load_fair: bool,
    /// Set by the first failure or stop: nothing more starts, and what runs is stopped.
    cancel: Arc<AtomicBool>,
    /// The folder of the logs, when shards run side by side.
    logs: Option<PathBuf>,
    locks: Locks,
    /// The checkout, as a run that waits for a lock of this one names it.
    checkout: String,
}

/// The log of one call, and the prefix its lines are shown with.
fn capture_of(logs: &Path, shard: usize, step: &Step) -> Capture {
    let name: String = step
        .hook
        .as_deref()
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    Capture {
        log: logs.join(format!("{}-{name}.log", step.stage)),
        prefix: format!("[{}] ", shard + 1),
    }
}

fn interrupted() -> Failure {
    Failure {
        message: "interrupted: nothing is recorded".to_owned(),
        code: 1,
    }
}

/// One call of a step's command.
fn call_once(
    gate: &Gate<'_>,
    shard: usize,
    step: &Step,
    spent: f64,
    waits: &Waits,
) -> Result<limited::Done, Failure> {
    let caller = Caller {
        spent: (spent > 0.0).then_some(spent),
        cancel: Some(Arc::clone(&gate.cancel)),
        capture: gate
            .logs
            .as_deref()
            .map(|logs| capture_of(logs, shard, step)),
        ..Caller::default()
    };
    // removed for a whole hook: an inherited value must not narrow a run recorded as whole
    let packages = (!step.packages.is_empty()).then(|| step.packages.join(" "));
    let done = limited::run(
        &step.command,
        &gate.args.tier,
        gate.limit,
        &caller,
        gate.load_fair,
        waits,
        &[(PACKAGES_VARIABLE, packages)],
    )?;
    if gate.interrupts.caught() {
        gate.cancel.store(true, Ordering::SeqCst);
        return Err(interrupted());
    }
    Ok(done)
}

/// Run a step. With --fix, a command that failed and rewrote files runs once more, and what it rewrote goes to
/// `fixed`.
fn call_hook(
    gate: &Gate<'_>,
    shard: usize,
    step: &Step,
    spent: f64,
    waits: &Waits,
    fixed: &mut BTreeSet<String>,
) -> Result<(limited::Done, bool), Failure> {
    if !gate.args.fix {
        return Ok((call_once(gate, shard, step, spent, waits)?, false));
    }
    let before = fix::snapshot(gate.disk)?;
    let first = call_once(gate, shard, step, spent, waits)?;
    let after = fix::snapshot(gate.disk)?;
    let changed = fix::changed(gate.disk, &before, &after)?;
    let again = !changed.is_empty() && first.code != 0 && first.end == limited::End::Own;
    let rewrote = !changed.is_empty();
    fixed.extend(changed);
    if !again {
        return Ok((first, rewrote));
    }
    let mut done = call_once(gate, shard, step, spent + first.counted, waits)?;
    done.wall += first.wall;
    done.counted += first.counted;
    let changed = fix::changed(gate.disk, &after, &fix::snapshot(gate.disk)?)?;
    if done.code == 0 && !changed.is_empty() {
        // a fixer that never settles
        done.code = 1;
    }
    fixed.extend(changed);
    Ok((done, rewrote))
}

/// The steps that ran before the last rewrite saw older files: run each again. It has to pass and change nothing.
fn recheck(
    gate: &Gate<'_>,
    steps: &[Step],
    mut spent: f64,
    waits: &Waits,
    ran: &mut Ran,
) -> Result<(), Failure> {
    for step in steps {
        let name = step.hook.clone().unwrap_or_else(|| step.stage.clone());
        let holder = Holder {
            tier: &gate.args.tier,
            hook: step.hook.as_deref(),
        };
        let Some(_held) = gate
            .locks
            .hold(&holder, &gate.checkout, || gate.interrupts.caught())?
        else {
            return Err(interrupted());
        };
        let before = fix::snapshot(gate.disk)?;
        let done = call_once(gate, 0, step, spent, waits)?;
        spent += done.counted;
        let changed = fix::changed(gate.disk, &before, &fix::snapshot(gate.disk)?)?;
        if done.code != 0 || !changed.is_empty() {
            ran.fixed.extend(changed);
            ran.stopped = done.end == limited::End::Limit;
            if let Some(hook) = ran
                .hooks
                .iter_mut()
                .find(|hook| Some(&hook.id) == step.hook.as_ref())
            {
                hook.result = HookResult::Fail;
            }
            ran.failed.push(name);
            break;
        }
    }
    Ok(())
}

/// Run the steps of one shard in order until one fails (not with `keep_going`), another shard did, or the
/// run is over twice its limit.
fn execute(gate: &Gate<'_>, shard: usize, steps: &[Step]) -> Result<Ran, Failure> {
    let args = gate.args;
    let waits = Waits::default();
    let mut spent = 0.0;
    let mut ran = Ran::default();
    // the steps before the last one that rewrote files
    let mut stale = 0;
    for (at, step) in steps.iter().enumerate() {
        let name = step.hook.clone().unwrap_or_else(|| step.stage.clone());
        let mut result = HookResult::Skipped;
        let mut seconds = None;
        let held = if gate.cancel.load(Ordering::SeqCst) {
            None
        } else {
            let holder = Holder {
                tier: &args.tier,
                hook: step.hook.as_deref(),
            };
            gate.locks.hold(&holder, &gate.checkout, || {
                gate.cancel.load(Ordering::SeqCst) || gate.interrupts.caught()
            })?
        };
        if gate.interrupts.caught() {
            gate.cancel.store(true, Ordering::SeqCst);
            return Err(interrupted());
        }
        if let Some(held) = held {
            ran.waited_s += held.waited_s;
            let (done, rewrote) = call_hook(gate, shard, step, spent, &waits, &mut ran.fixed)?;
            if rewrote {
                stale = at;
            }
            if done.code == 127 {
                gate.cancel.store(true, Ordering::SeqCst);
                return Err(Failure::usage(format!(
                    "cannot run {}",
                    step.command.join(" ")
                )));
            }
            spent += done.counted;
            // what another shard's failure cut short did not end by itself
            if done.end != limited::End::Cancelled {
                ran.count += 1;
                ran.stopped = done.end == limited::End::Limit;
                result = if done.code == 0 {
                    HookResult::Pass
                } else {
                    ran.failed.push(name.clone());
                    HookResult::Fail
                };
                seconds = Some(done.wall);
            }
            if done.end == limited::End::Limit || (result == HookResult::Fail && !args.keep_going) {
                gate.cancel.store(true, Ordering::SeqCst);
            }
            if done.end == limited::End::Limit {
                output::error(&format!(
                    "stopped: over twice the {} time limit of {} s, in {}",
                    args.tier,
                    gate.limit,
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
    if ran.failed.is_empty() && !ran.stopped {
        recheck(
            gate,
            steps.get(..stale).unwrap_or_default(),
            spent,
            &waits,
            &mut ran,
        )?;
    }
    Ok(ran)
}

/// The folder of the hook logs, under the git folder.
fn logs_of(disk: &Disk) -> Result<PathBuf, Failure> {
    let (code, out) = disk.git(&["rev-parse", "--git-path", "tierline/run"]);
    if code != 0 {
        return Err(Failure::usage("git rev-parse --git-path failed"));
    }
    let logs = disk.root.join(out.trim_end_matches('\n'));
    std::fs::create_dir_all(&logs)
        .map_err(|error| Failure::usage(format!("{}: {error}", logs.display())))?;
    Ok(logs)
}

/// Run the shards side by side, one in this thread when there is only one.
fn execute_all(
    disk: &Disk,
    args: &RunArgs,
    shards: &[&[Step]],
    locks: BTreeMap<String, Vec<String>>,
) -> Result<Ran, Failure> {
    let (limit, load_fair) = limit_for(&args.tier, &args.dir)?;
    let interrupts = Interrupts::watch()?;
    let gate = Gate {
        args,
        disk,
        interrupts: &interrupts,
        limit,
        load_fair,
        cancel: Arc::new(AtomicBool::new(false)),
        logs: (shards.len() > 1).then(|| logs_of(disk)).transpose()?,
        locks: Locks::of(disk, locks)?,
        checkout: disk
            .root
            .canonicalize()
            .unwrap_or_else(|_| disk.root.clone())
            .display()
            .to_string(),
    };
    let done: Vec<Result<Ran, Failure>> = std::thread::scope(|scope| {
        let gate = &gate;
        // every shard is started before the first is waited for
        let mut running = Vec::with_capacity(shards.len());
        for (shard, steps) in shards.iter().enumerate() {
            running.push(scope.spawn(move || execute(gate, shard, steps)));
        }
        running
            .into_iter()
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|_| Err(Failure::usage("a shard of the run broke off")))
            })
            .collect()
    });
    let mut all = Ran::default();
    for ran in done {
        let ran = ran?;
        all.hooks.extend(ran.hooks);
        all.failed.extend(ran.failed);
        all.fixed.extend(ran.fixed);
        all.stopped |= ran.stopped;
        all.count += ran.count;
        // the shards wait side by side
        all.waited_s = all.waited_s.max(ran.waited_s);
    }
    if let Some(logs) = &gate.logs {
        output::error(&format!("logs: {}", logs.display()));
    }
    Ok(all)
}

/// The shards of the plan, `None` when none are asked for.
fn split(
    disk: &Disk,
    args: &RunArgs,
    plan: &Plan,
    files: &Files,
    stages: &[&str],
    locks: &BTreeMap<String, Vec<String>>,
) -> Result<Option<Vec<Lane>>, Failure> {
    if args.shards.is_none() && args.budget.is_none() {
        return Ok(None);
    }
    let text = ledger::lines(disk, &args.notes)?.unwrap_or_default();
    let times = times_from_records(&record::parse(&text).records, ledger::RECENT);
    let cores = std::thread::available_parallelism()
        .ok()
        .and_then(|cores| u32::try_from(cores.get()).ok())
        .and_then(NonZeroU32::new)
        .unwrap_or(NonZeroU32::MIN);
    let sharding = Sharding {
        times: &times,
        shards: args.shards,
        budget_s: args.budget,
        cores,
        locks,
    };
    lanes(
        plan,
        files.config.as_deref(),
        &files.all,
        stages,
        args.runner.runner(),
        &sharding,
    )
    .map(Some)
    .map_err(Failure::usage)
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
    shards: Option<&[Lane]>,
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
        shards,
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
                fixed: &[],
            },
        );
    }
    Ok(true)
}

/// Record the run, when it is about the commit: the tree the hooks read has to be the committed one. After
/// --fix changed files, only a pass is recorded, for the tree with the changes: committing them gives that tree.
fn keep(
    disk: &Disk,
    args: &RunArgs,
    before: &Before,
    (deferred, shadow): (Option<&[String]>, Option<Shadow>),
    ran: &Ran,
    run_s: f64,
) -> Result<bool, Failure> {
    let passed = ran.failed.is_empty() && !ran.stopped;
    let fixed_tree = (!ran.fixed.is_empty() && passed)
        .then(|| fix::snapshot(disk))
        .transpose()?;
    let about_commit = before.clean
        && before.commit == ledger::object(disk, "HEAD", "commit").ok()
        && match (&fixed_tree, passed) {
            (Some(_), _) => true,
            (None, true) => ledger::clean(disk)?,
            (None, false) => ran.fixed.is_empty(),
        };
    let tree = fixed_tree.as_ref().or(before.tree.as_ref());
    let (Some(commit), Some(tree), Some(deferred), true) =
        (&before.commit, tree, deferred, about_commit)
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
            shadow,
        },
    )?;
    Ok(true)
}

fn resolve_tier<'a>(tier: &'a str, file: &FlowFile) -> &'a str {
    if file.periodic.contains_key(tier) {
        return tier;
    }
    match tier {
        "T0" => "commit",
        "T1" => "push",
        "T2" => "landing",
        "T3" => "after-merge",
        "T4" => "nightly",
        other => other,
    }
}

fn shell_command(line: &str) -> Vec<String> {
    #[cfg(unix)]
    {
        vec!["sh".to_owned(), "-c".to_owned(), line.to_owned()]
    }
    #[cfg(not(unix))]
    {
        vec!["cmd".to_owned(), "/C".to_owned(), line.to_owned()]
    }
}

/// Run declared `[fix]` commands for the tier before the tier's hooks.
fn run_fix_commands(
    disk: &Disk,
    args: &RunArgs,
    file: &FlowFile,
) -> Result<BTreeSet<String>, Failure> {
    let commands = file.fix_commands(&args.tier);
    if commands.is_empty() {
        output::line(&format!("fix: no fix commands declared for {}", args.tier));
        return Ok(BTreeSet::new());
    }
    let (limit, load_fair) = limit_for(&args.tier, &args.dir)?;
    let waits = Waits::default();
    let mut fixed = BTreeSet::new();
    let mut spent = 0.0;
    for cmd in commands {
        output::line(&tierline_core::text::printable(&format!("fix: {cmd}")));
        let before = fix::snapshot(disk)?;
        let caller = Caller {
            spent: (spent > 0.0).then_some(spent),
            cwd: Some(disk.root.clone()),
            ..Caller::default()
        };
        let done = limited::run(
            &shell_command(cmd),
            &args.tier,
            limit,
            &caller,
            load_fair,
            &waits,
            &[],
        )?;
        spent += done.counted;
        let after = fix::snapshot(disk)?;
        fixed.extend(fix::changed(disk, &before, &after)?);
        if done.end == limited::End::Limit {
            return Err(Failure {
                message: format!(
                    "stopped: fix command over twice the {} time limit of {limit} s: {}",
                    args.tier,
                    tierline_core::text::printable(cmd)
                ),
                code: STOPPED,
            });
        }
        if done.code != 0 {
            return Err(Failure {
                message: format!(
                    "fix command failed (exit {}): {}",
                    done.code,
                    tierline_core::text::printable(cmd)
                ),
                code: 1,
            });
        }
    }
    Ok(fixed)
}

pub(crate) fn run(args: &RunArgs) -> Result<ExitCode, Failure> {
    let disk = select::checkout_at(&args.dir)?;
    let file = flow_of(&disk.root)?;
    let mut args = args.clone();
    args.tier = resolve_tier(&args.tier, &file).to_owned();
    let args = &args;
    ledger::known_tier(&disk, &args.tier)?;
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
    let mut plan = plan(
        &chosen.selection,
        files.config.as_deref(),
        &files.all,
        &stages,
        args.runner.runner(),
    );
    if args.order == Order::FailFirst {
        plan.fail_first(&ledger::ranking(&disk, &args.notes)?);
    }
    let shards = split(&disk, args, &plan, &files, &stages, &file.locks)?;
    if args.dry_run {
        let found = (chosen.base, chosen.head);
        return dry_run(args, found, &chosen.selection, &plan, shards.as_deref());
    }
    no_skip_variable()?;
    let started = Instant::now();
    let before = Before::of(&disk)?;
    if carried(&disk, args, &before)? {
        return Ok(ExitCode::SUCCESS);
    }
    let order: Vec<&[Step]> = shards.as_ref().map_or_else(
        || vec![plan.steps.as_slice()],
        |shards| shards.iter().map(|lane| lane.steps.as_slice()).collect(),
    );
    let shadow = select::shadow_map(&file, &chosen.selection).map(|map| Shadow {
        map,
        would_skip: chosen.selection.would_skip.clone(),
    });
    let pre_fixed = if args.fix {
        run_fix_commands(&disk, args, &file)?
    } else {
        BTreeSet::new()
    };
    let mut ran = execute_all(&disk, args, &order, file.locks)?;
    ran.fixed.extend(pre_fixed);
    // a run that waits for its turn is not slow
    let run_s = (started.elapsed().as_secs_f64() - ran.waited_s).max(0.0);
    if let Some(path) = &args.hooks_log {
        hooks_log(path, &ran.hooks)?;
    }
    let left = (plan.deferred.as_deref(), shadow);
    let recorded = keep(&disk, args, &before, left, &ran, run_s)?;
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
    let fixed: Vec<String> = ran.fixed.iter().cloned().collect();
    if !fixed.is_empty() {
        output::line(&tierline_core::text::printable(&format!(
            "fixed: {}",
            fixed.join(", ")
        )));
    }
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
                fixed: &fixed,
            },
        );
    }
    Ok(ExitCode::from(code))
}
