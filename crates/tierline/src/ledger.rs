//! `record`: tier records as git notes. Local `git` only: the caller fetches and pushes the notes ref.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Subcommand};
use serde::{Deserialize, Serialize};
use tierline_core::check::Checkout as _;
use tierline_core::order::Ranking;
use tierline_core::record::{self, DEFAULT_REF, HookRun, Record, Shadow, Standing, TIERS};
use tierline_core::time;

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of};
use crate::output;
use crate::report::{folder, json_line, now};

const TOOL: &str = concat!("tierline ", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Subcommand)]
pub(crate) enum Action {
    /// Add one record to a commit's note and print it.
    Add(AddArgs),
    /// Exit 0 when the records prove a pass of the commit's tree; one JSON object.
    Check(CheckArgs),
    /// Merge a fetched notes ref into the local one.
    Merge(MergeArgs),
}

#[derive(Debug, Args)]
pub(crate) struct Place {
    /// The repo folder.
    #[arg(long, default_value = ".")]
    dir: PathBuf,
    /// The notes ref of the records.
    #[arg(long = "ref", default_value = DEFAULT_REF, value_parser = notes_ref)]
    notes: String,
}

#[derive(Debug, Args)]
pub(crate) struct AddArgs {
    /// The tier that ran: a built-in one or a `[periodic.<name>]` of dev-flow.toml.
    #[arg(long)]
    tier: String,
    /// How it ended.
    #[arg(long, value_parser = ["pass", "fail"])]
    result: String,
    /// The commit it ran on.
    #[arg(long, default_value = "HEAD")]
    commit: String,
    /// The hooks a selective run skipped (`skipped` of `select`).
    #[arg(long, num_args = 1.., value_name = "ID")]
    deferred: Vec<String>,
    /// The seconds of the run.
    #[arg(long, value_parser = seconds)]
    run_s: Option<f64>,
    /// How many hooks ran.
    #[arg(long)]
    ran: Option<u64>,
    /// JSON lines {"id","result","s"}: what each hook did (pass, fail or skipped).
    #[arg(long, value_name = "FILE")]
    hooks: Option<PathBuf>,
    /// The saved answer of `select` for this commit: keeps what zones in shadow mode would have skipped.
    #[arg(long, value_name = "FILE")]
    selection: Option<PathBuf>,
    /// A name for this machine; none is written without it. A pushed note is as public as the remote.
    #[arg(long)]
    machine: Option<String>,
    #[command(flatten)]
    place: Place,
}

#[derive(Debug, Args)]
pub(crate) struct CheckArgs {
    /// The commit to ask about.
    commit: String,
    /// The tier whose pass is asked for.
    #[arg(long)]
    tier: String,
    /// Accept a selective pass, one with deferred hooks.
    #[arg(long)]
    allow_deferred: bool,
    #[command(flatten)]
    place: Place,
}

#[derive(Debug, Args)]
pub(crate) struct MergeArgs {
    /// The notes ref to merge in, e.g. `refs/notes/remotes/origin/tierline`.
    #[arg(value_parser = notes_ref)]
    from: String,
    #[command(flatten)]
    place: Place,
}

/// `git` would put any other name under `refs/notes/`.
pub(crate) fn notes_ref(name: &str) -> Result<String, String> {
    if name.starts_with("refs/notes/") {
        Ok(name.to_owned())
    } else {
        Err("a notes ref starts with refs/notes/".to_owned())
    }
}

fn seconds(text: &str) -> Result<f64, String> {
    text.parse()
        .ok()
        .filter(|s: &f64| s.is_finite() && *s >= 0.0)
        .ok_or_else(|| "not a number of seconds".to_owned())
}

/// The output of a `git` call, or a failure that says `what` could not be done.
fn git(disk: &Disk, args: &[&str], what: &str) -> Result<String, Failure> {
    let (code, out) = disk.git(args);
    if code == 0 {
        Ok(out.trim().to_owned())
    } else {
        Err(Failure::usage(what))
    }
}

fn disk(dir: &Path) -> Result<Disk, Failure> {
    let disk = Disk { root: folder(dir)? };
    git(&disk, &["rev-parse", "--git-dir"], "not a git repository")?;
    Ok(disk)
}

/// The object a revision such as `HEAD^{tree}` names.
pub(crate) fn object(disk: &Disk, name: &str, kind: &str) -> Result<String, Failure> {
    let spec = format!("{name}^{{{kind}}}");
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &spec,
    ];
    git(disk, &args, &format!("unknown commit: {name}"))
}

/// Whether the ref is there.
pub(crate) fn has_ref(disk: &Disk, name: &str) -> bool {
    disk.git(&["show-ref", "--verify", "--quiet", name]).0 == 0
}

/// Every line of every note of the ref; `None` without the ref.
pub(crate) fn lines(disk: &Disk, notes: &str) -> Result<Option<String>, Failure> {
    if !has_ref(disk, notes) {
        return Ok(None);
    }
    // One process reads all the notes; what a user's `grep.*` settings could add is turned off.
    let (code, out) = disk.git(&[
        "grep",
        "-h",
        "--text",
        "--no-color",
        "--no-line-number",
        "--no-column",
        "--no-recurse-submodules",
        "-e",
        "",
        notes,
        "--",
        // the whole tree, also from a subfolder
        ":/",
    ]);
    // Exit 1: no line at all.
    match code {
        0 => Ok(Some(out)),
        1 => Ok(Some(String::new())),
        _ => Err(Failure::usage(format!("{notes} cannot be read"))),
    }
}

/// The records and commits the fail-first order looks at.
pub(crate) const RECENT: NonZeroUsize = NonZeroUsize::MIN.saturating_add(19);

/// The fail-first order by the records; a repo without any has none.
pub(crate) fn ranking(disk: &Disk, notes: &str) -> Result<Ranking, Failure> {
    let text = lines(disk, notes)?.unwrap_or_default();
    let count = format!("--max-count={RECENT}");
    let (code, out) = disk.git(&["rev-list", &count, "HEAD", "--"]);
    let branch: Vec<String> = if code == 0 {
        out.lines().map(str::to_owned).collect()
    } else {
        Vec::new()
    };
    Ok(Ranking::of(&record::parse(&text).records, &branch, RECENT))
}

/// A built-in tier, or a periodic one the repo declares.
pub(crate) fn known_tier(disk: &Disk, tier: &str) -> Result<(), Failure> {
    if TIERS.contains(&tier) || flow_of(&disk.root)?.periodic.contains_key(tier) {
        return Ok(());
    }
    Err(Failure::usage(format!(
        "unknown tier {tier}: use one of {} or a [periodic.<name>] of dev-flow.toml",
        TIERS.join(", ")
    )))
}

fn hook_runs(path: &Path) -> Result<Vec<HookRun>, Failure> {
    let at = path.display();
    let text =
        std::fs::read_to_string(path).map_err(|error| Failure::usage(format!("{at}: {error}")))?;
    (1_usize..)
        .zip(text.lines())
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(number, line)| {
            serde_json::from_str::<HookRun>(line)
                .ok()
                .filter(|run| run.s.is_none_or(|s| (0.0..=1e9).contains(&s)))
                .ok_or_else(|| {
                    Failure::usage(format!(
                        "{at}: line {number}: not {{\"id\":\"ID\",\"result\":\"pass|fail|skipped\",\"s\":SECONDS}}"
                    ))
                })
        })
        .collect()
}

/// Whether the work tree has no change that a run could have read.
pub(crate) fn clean(disk: &Disk) -> Result<bool, Failure> {
    let status = [
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--ignore-submodules=none",
    ];
    Ok(git(disk, &status, "git status failed")?.is_empty())
}

/// What a new record says.
pub(crate) struct Entry<'a> {
    pub commit: &'a str,
    pub tree: &'a str,
    pub tier: &'a str,
    pub result: &'a str,
    pub run_s: Option<f64>,
    pub machine: Option<String>,
    pub deferred: &'a [String],
    pub ran: Option<u64>,
    pub hooks: Option<Vec<HookRun>>,
    pub shadow: Option<Shadow>,
}

/// What the answer of `tierline select` says about zones in shadow mode; its other fields are not read.
#[derive(Deserialize)]
struct SelectAnswer {
    head: Option<String>,
    zones_map: Option<String>,
    #[serde(default)]
    would_skip: Vec<String>,
    #[serde(default)]
    zone_modes: std::collections::BTreeMap<String, String>,
}

/// The shadow evidence of a saved `select` answer, which has to be about `commit`; `None` when the zones gave none.
fn shadow_of(path: &Path, commit: &str) -> Result<Option<Shadow>, Failure> {
    let at = path.display();
    let answer: SelectAnswer = std::fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
        .map_err(|error| Failure::usage(format!("{at}: {error}")))?;
    if answer.head.as_deref() != Some(commit) {
        return Err(Failure::usage(format!(
            "{at}: the selection is not of commit {commit}"
        )));
    }
    Ok(answer.zones_map.map(|map| Shadow {
        map,
        would_skip: answer.would_skip,
        zone_modes: answer.zone_modes,
    }))
}

/// Add the record to the commit's note; the line that was written.
pub(crate) fn append(disk: &Disk, notes: &str, entry: &Entry<'_>) -> Result<String, Failure> {
    let record = Record {
        schema: record::SCHEMA.to_owned(),
        commit: entry.commit.to_owned(),
        tree: entry.tree.to_owned(),
        tier: entry.tier.to_owned(),
        result: entry.result.to_owned(),
        tool: TOOL.to_owned(),
        ts: time::iso(now()),
        run_s: entry.run_s,
        machine: entry.machine.clone(),
        deferred: Some(entry.deferred.to_vec()),
        ran: entry.ran,
        hooks: entry.hooks.clone(),
        shadow: entry.shadow.clone(),
    };
    let line = serde_json::to_string(&record).map_err(|error| Failure::usage(error.to_string()))?;
    let notes = format!("--ref={notes}");
    git(
        disk,
        &["notes", &notes, "append", "-m", &line, entry.commit],
        "git notes append failed (are user.name and user.email set?)",
    )?;
    Ok(line)
}

fn add(args: &AddArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.place.dir)?;
    known_tier(&disk, &args.tier)?;
    let commit = object(&disk, &args.commit, "commit")?;
    let tree = object(&disk, &commit, "tree")?;
    // A gate reads the work tree: with changes in it, a pass is not about the commit.
    if args.result == "pass" && object(&disk, "HEAD", "commit")? == commit && !clean(&disk)? {
        return Err(Failure {
            message: "not recorded: the work tree has changes, so the pass is not of this commit"
                .to_owned(),
            code: 1,
        });
    }
    let line = append(
        &disk,
        &args.place.notes,
        &Entry {
            commit: &commit,
            tree: &tree,
            tier: &args.tier,
            result: &args.result,
            run_s: args.run_s,
            machine: args.machine.clone(),
            deferred: &args.deferred,
            ran: args.ran,
            hooks: args.hooks.as_deref().map(hook_runs).transpose()?,
            shadow: args
                .selection
                .as_deref()
                .map(|path| shadow_of(path, &commit))
                .transpose()?
                .flatten(),
        },
    )?;
    output::line(&line);
    Ok(ExitCode::SUCCESS)
}

#[derive(Serialize)]
struct Answer<'a> {
    schema_version: u32,
    commit: &'a str,
    tree: &'a str,
    tier: &'a str,
    ok: bool,
    /// Why not.
    reason: Option<String>,
    /// What the best pass skipped.
    deferred: &'a [String],
    /// The records of this tree, of every tier.
    records: Vec<&'a Record>,
    /// Lines that name this tree and are no record.
    unreadable: usize,
}

fn check(args: &CheckArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.place.dir)?;
    known_tier(&disk, &args.tier)?;
    let commit = object(&disk, &args.commit, "commit")?;
    let tree = object(&disk, &commit, "tree")?;
    let text = lines(&disk, &args.place.notes)?;
    let found = record::parse(text.as_deref().unwrap_or_default());
    let standing = record::standing(&found.records, &tree, &[&args.tier], now());
    let records: Vec<&Record> = found.records.iter().filter(|r| r.tree == tree).collect();
    let deferred = match standing {
        Standing::Passed(best) => best.deferred.as_deref().unwrap_or_default(),
        Standing::Nothing | Standing::Failed => &[],
    };
    let reason = match standing {
        Standing::Passed(_) if deferred.is_empty() || args.allow_deferred => None,
        Standing::Passed(_) => Some("only a selective pass: hooks are deferred".to_owned()),
        Standing::Failed => Some("a failure of this tree is not superseded".to_owned()),
        Standing::Nothing if text.is_none() => Some(format!("no {}", args.place.notes)),
        Standing::Nothing
            if records.iter().any(|record| {
                record.tier == args.tier && record.result == "pass" && record.ran == Some(0)
            }) =>
        {
            Some("the pass ran no hook, so it proves nothing".to_owned())
        }
        Standing::Nothing => Some("no record that proves a pass of this tree".to_owned()),
    };
    let ok = reason.is_none();
    json_line(&Answer {
        schema_version: SCHEMA_VERSION,
        commit: &commit,
        tree: &tree,
        tier: &args.tier,
        ok,
        reason,
        deferred,
        records,
        unreadable: found
            .unreadable
            .iter()
            .filter(|line| line.contains(&tree))
            .count(),
    })?;
    Ok(ExitCode::from(u8::from(!ok)))
}

fn merge(args: &MergeArgs) -> Result<ExitCode, Failure> {
    let disk = disk(&args.place.dir)?;
    let (from, into) = (&args.from, &args.place.notes);
    if !has_ref(&disk, from) {
        return Err(Failure::usage(format!("no {from}: fetch it first")));
    }
    let notes = format!("--ref={into}");
    git(
        &disk,
        &["notes", &notes, "merge", "-q", "-s", "cat_sort_uniq", from],
        "git notes merge failed (are user.name and user.email set?)",
    )?;
    output::line(&format!("merged {from} into {into}"));
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn record(action: &Action) -> Result<ExitCode, Failure> {
    match action {
        Action::Add(args) => add(args),
        Action::Check(args) => check(args),
        Action::Merge(args) => merge(args),
    }
}
