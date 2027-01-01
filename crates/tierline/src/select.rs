//! `select`: ask `git` what a branch touched and let the core name the hooks.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, ValueEnum};
use serde::Serialize;
use tierline_core::check::Checkout;
use tierline_core::flow::{FlowFile, ZoneFile, Zones};
use tierline_core::order::Ranking;
use tierline_core::record::{self, DEFAULT_REF};
use tierline_core::run;
use tierline_core::select::{
    self, Change, Manifest, Mode, PeriodicState, Request, Runner, Selection, raw_changes,
};

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of};
use crate::ledger;
use crate::output;
use crate::report::now;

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

/// The parsed zone file of `disk` when any zone uses `zone:<name>` references; `None` when none are used,
/// or when the file is missing, unreadable or invalid.
pub(crate) fn zone_file_of(disk: &Disk, zones: &Zones) -> Option<ZoneFile> {
    if !zones.has_zone_refs() {
        return None;
    }
    let text = disk.read(zones.zone_file_path())?;
    ZoneFile::parse(&text).ok()
}

/// The map of zones that judged this selection without skipping anything: what a record keeps as evidence.
pub(crate) fn shadow_map(
    file: &FlowFile,
    selection: &Selection,
    zone_file: Option<&ZoneFile>,
) -> Option<String> {
    let asked = selection.mode == Mode::Selective
        && !file.zones.enforces_all()
        && !file.zones.zones.is_empty();
    asked.then(|| file.zones.map_id_with_zones(&file.full_on, zone_file))
}

/// What `git` says about the branch.
#[derive(Default)]
struct Diff {
    base: Option<String>,
    head: Option<String>,
    changes: Vec<Change>,
}

/// The output of a `git` call, `None` when it fails.
pub(crate) fn git(disk: &Disk, args: &[&str]) -> Option<String> {
    let (code, out) = disk.git(args);
    (code == 0).then_some(out)
}

/// A NUL-separated list.
fn list(output: &str) -> impl Iterator<Item = String> {
    output.split_terminator('\0').map(str::to_owned)
}

pub(crate) fn commit(disk: &Disk, name: &str) -> Option<String> {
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
    diff.changes.extend(untracked.iter().map(|path| Change {
        symlink: disk.root.join(path).is_symlink(),
        ..Change::file(path)
    }));
    Ok(())
}

/// The files of a checkout that the hooks are read from and judged by.
pub(crate) struct Files {
    /// Tracked and untracked, not the ignored ones.
    pub all: Vec<String>,
    pub untracked: Vec<String>,
    /// The text of the root hook config.
    pub config: Option<String>,
    /// The path of the root hook config, when one exists.
    pub config_path: Option<&'static str>,
}

pub(crate) fn files_of(disk: &Disk) -> Result<Files, Failure> {
    let ls = |options: &[&str]| {
        let args = [&["ls-files", "-z"], options].concat();
        git(disk, &args).ok_or_else(|| Failure::usage("git ls-files failed"))
    };
    let untracked: Vec<String> = list(&ls(&["--others", "--exclude-standard"])?).collect();
    let mut all: Vec<String> = list(&ls(&[])?).collect();
    // the index still lists a file that was deleted and not staged
    all.retain(|path| disk.root.join(path).symlink_metadata().is_ok());
    all.extend(untracked.iter().cloned());
    let config_path = [".pre-commit-config.yaml", ".pre-commit-config.yml"]
        .into_iter()
        .find(|path| disk.is_file(path));
    let config = config_path.and_then(|path| disk.read(path));
    Ok(Files {
        all,
        untracked,
        config,
        config_path,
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
    pub zone_file: Option<ZoneFile>,
}

/// The current host name, from `HOSTNAME`/`HOST` or `hostname`.
pub(crate) fn host() -> Option<String> {
    if let Some(name) = std::env::var_os("HOSTNAME")
        .or_else(|| std::env::var_os("HOST"))
        .and_then(|value| value.into_string().ok())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        return Some(name);
    }
    let (code, out) = crate::checkout::run(Path::new("hostname"), &[], Path::new("."));
    (code == 0)
        .then(|| out.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Evaluate periodic freshness for every zone with `requires-periodic`, by zone name: each by its own max age (else
/// the tier's), from the records at the notes ref `notes`.
fn periodic_states(
    disk: &Disk,
    file: &FlowFile,
    merge_base: Option<&str>,
    notes: &str,
) -> BTreeMap<String, PeriodicState> {
    let zones: Vec<_> = file
        .zones
        .zones
        .iter()
        .filter_map(|(name, zone)| {
            let tier = zone.requires_periodic.as_deref()?;
            let age = zone
                .max_age_s
                .or_else(|| file.periodic.get(tier).map(|periodic| periodic.max_age_s));
            Some((name, tier, age))
        })
        .collect();
    if zones.is_empty() {
        return BTreeMap::new();
    }
    let text = ledger::lines(disk, notes)
        .ok()
        .flatten()
        .unwrap_or_default();
    let records = record::parse(&text).records;
    let machine = host();
    let at = now();
    zones
        .into_iter()
        .map(|(name, tier, max_age_s)| {
            let state = match (merge_base, max_age_s) {
                (Some(base), Some(max_age)) => select::periodic_state(
                    &records,
                    tier,
                    max_age,
                    machine.as_deref(),
                    at,
                    |commit| disk.git(&["merge-base", "--is-ancestor", commit, base]).0 == 0,
                ),
                (None, _) => PeriodicState {
                    ok: false,
                    passed_hooks: Vec::new(),
                    has_hooks: false,
                    reason: Some("no merge base".to_owned()),
                },
                (_, None) => PeriodicState {
                    ok: false,
                    passed_hooks: Vec::new(),
                    has_hooks: false,
                    reason: Some(format!("no max-age configured for {tier}")),
                },
            };
            (name.clone(), state)
        })
        .collect()
}

/// The hooks that the changes since `base` need; without a base every hook.
pub(crate) fn choose(
    disk: &Disk,
    file: &FlowFile,
    files: &Files,
    base: Option<&str>,
    stages: &[&str],
    runner: Runner,
    notes: &str,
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
    let base_config = match (diff.base.as_deref(), files.config_path) {
        (Some(merge_base), Some(path)) if select::config_changed(&diff.changes) => {
            let spec = format!("{merge_base}:{path}");
            git(disk, &["show", &spec])
        }
        _ => None,
    };
    let zone_file = zone_file_of(disk, &file.zones);
    let periodic = periodic_states(disk, file, diff.base.as_deref(), notes);
    let selection = select::select(&Request {
        config: files.config.as_deref(),
        base_config: base_config.as_deref(),
        files: &files.all,
        changes: &diff.changes,
        full,
        full_on: &file.full_on,
        zones: &file.zones,
        zone_file: zone_file.as_ref(),
        periodic: &periodic,
        narrow: &file.narrow,
        narrow_enforce: file.narrow_enforce,
        manifests: &manifests,
        stages,
        runner,
    });
    Chosen {
        base: diff.base,
        head: diff.head,
        selection,
        zone_file,
    }
}

/// One command for each hook, fail-first; a runner keeps its own order inside one command.
fn reorder(
    selection: &mut Selection,
    files: &Files,
    stages: &[&str],
    runner: Runner,
    ranking: &Ranking,
    narrow_enforce: bool,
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
        selection.command = plan
            .steps
            .into_iter()
            .map(|step| {
                if narrow_enforce {
                    select::narrowed_command(step.command, &step.packages)
                } else {
                    step.command
                }
            })
            .collect();
    }
}

pub(crate) fn select(args: &SelectArgs) -> Result<ExitCode, Failure> {
    let disk = checkout_at(&args.dir)?;
    let mut file = flow_of(&disk.root)?;
    let files = files_of(&disk)?;

    if args.shadow {
        file.zones.force_shadow();
    }
    file.narrow_enforce &= !args.shadow;
    let chosen = choose(
        &disk,
        &file,
        &files,
        Some(&args.base),
        &stage_names(&args.stages),
        args.runner.runner(),
        DEFAULT_REF,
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
            file.narrow_enforce,
        );
    }
    let answer = Answer {
        schema_version: SCHEMA_VERSION,
        base: chosen.base,
        head: chosen.head,
        zones_map: shadow_map(&file, &chosen.selection, chosen.zone_file.as_ref()),
        selection: chosen.selection,
    };
    let line = serde_json::to_string(&answer).map_err(|error| Failure::usage(error.to_string()))?;
    output::line(&line);
    Ok(ExitCode::SUCCESS)
}
