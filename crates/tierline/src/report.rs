//! Gather local evidence for `proof`, `stats` and `flaky`, then print their answers.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

use clap::Args;
use serde::Serialize;
use tierline_core::check::{Checkout as _, State, proof};
use tierline_core::record::{self, DEFAULT_REF};
use tierline_core::text::printable;
use tierline_core::{shadow, stats, time};

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, Versioned, flow_of};
use crate::{ledger, output};

#[derive(Debug, Args)]
pub(crate) struct ProofArgs {
    /// The checkout to prove.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// A saved `gh run list --branch main --status completed --json conclusion,createdAt,event,workflowName`.
    #[arg(long)]
    nightly_runs: Option<PathBuf>,
    /// Timed runs, JSON lines with `ts`, `tier`, `run_s` and optionally `repo`.
    #[arg(long)]
    runs: Option<PathBuf>,
    /// Judge `time` and `deferred` by the tier records of this clone's notes (`--records=REF` for another ref).
    #[arg(
        long,
        value_name = "REF",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = DEFAULT_REF,
        value_parser = ledger::notes_ref,
        conflicts_with = "runs"
    )]
    records: Option<String>,
    /// The repo's name in the `--runs` rows; default: the folder's name.
    #[arg(long)]
    name: Option<String>,
    /// One JSON object per condition.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
pub(crate) struct StatsArgs {
    /// The checkout whose tags and history are read.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// The ship log, JSON lines: one per landing attempt, with `ts` and `repo`.
    #[arg(long)]
    log: Option<PathBuf>,
    /// Only the log rows of this repo.
    #[arg(long, requires = "log")]
    repo: Option<String>,
    /// Only what happened from this day on (YYYY-MM-DD, UTC).
    #[arg(long)]
    since: Option<String>,
    /// One JSON object.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Report<'a> {
    schema_version: u32,
    tags: &'a [stats::TagStats],
    #[serde(skip_serializing_if = "Option::is_none")]
    repos: Option<&'a [stats::RepoStats]>,
    failed_stages: &'a [stats::StageStats],
}

pub(crate) fn folder(dir: &Path) -> Result<PathBuf, Failure> {
    dir.canonicalize()
        .ok()
        .filter(|dir| dir.is_dir())
        .ok_or_else(|| Failure::usage(format!("{} is not a folder", dir.display())))
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or_default()
}

fn record(path: Option<&Path>) -> proof::Record {
    path.map_or(proof::Record::Absent, |path| {
        std::fs::read_to_string(path).map_or(proof::Record::Unreadable, proof::Record::Text)
    })
}

/// Whether `git` may run the file; where there are no mode bits, any file.
fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// The pre-commit hook `git` would run in this clone.
fn hook(disk: &Disk) -> proof::Hook {
    let (code, top) = disk.git(&["rev-parse", "--show-toplevel"]);
    if code != 0 {
        return proof::Hook::NoFolder;
    }
    let top = Path::new(top.trim_end_matches(['\r', '\n'])).canonicalize();
    if top.ok().as_deref() != Some(disk.root.as_path()) {
        return proof::Hook::NotTheTop;
    }
    let (code, out) = disk.git(&["rev-parse", "--path-format=absolute", "--git-path", "hooks"]);
    if code != 0 {
        return proof::Hook::NoFolder;
    }
    let shim = Path::new(out.trim_end_matches(['\r', '\n'])).join("pre-commit");
    // omma:ignore rust-fs-dynamic-path read-only, of the hook git itself would run, as the user
    match std::fs::read_to_string(&shim) {
        Ok(text) => proof::Hook::Script {
            text,
            executable: executable(&shim),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => proof::Hook::Missing,
        Err(_) => proof::Hook::Unreadable,
    }
}

pub(crate) fn json_line<T: Serialize>(value: &T) -> Result<(), Failure> {
    let line = serde_json::to_string(value).map_err(|error| Failure::usage(error.to_string()))?;
    output::line(&line);
    Ok(())
}

/// The records the caller asked for, with the history they are about.
fn records(disk: &Disk, notes: Option<&str>) -> Result<proof::Ledger, Failure> {
    let Some(notes) = notes else {
        return Ok(if ledger::has_ref(disk, DEFAULT_REF) {
            proof::Ledger::NotAsked
        } else {
            proof::Ledger::Unused
        });
    };
    // The landed history of the default branch; a clone without a remote has only its own.
    let history = |from| {
        let (code, out) = disk.git(&["log", "--first-parent", from, "--format=%H %T %ct", "--"]);
        (code == 0).then_some(out)
    };
    Ok(proof::Ledger::Read {
        notes: notes.to_owned(),
        lines: ledger::lines(disk, notes)?,
        history: history("origin/HEAD").or_else(|| history("HEAD")),
    })
}

pub(crate) fn proof(args: &ProofArgs) -> Result<ExitCode, Failure> {
    let root = folder(&args.dir)?;
    let name = args.name.clone().unwrap_or_else(|| {
        let folder = root.file_name().unwrap_or_default();
        folder.to_string_lossy().into_owned()
    });
    let disk = Disk { root };
    let evidence = proof::Evidence {
        hook: hook(&disk),
        nightly_runs: record(args.nightly_runs.as_deref()),
        runs: record(args.runs.as_deref()),
        records: records(&disk, args.records.as_deref())?,
        name,
        now: now(),
    };
    let findings = proof::prove(&disk, &evidence);
    for finding in &findings {
        if args.json {
            json_line(&Versioned {
                schema_version: SCHEMA_VERSION,
                finding,
            })?;
        } else {
            let state = match finding.state {
                State::Ok => "ok",
                State::Fail => "fail",
                State::Unknown => "unknown",
                State::NotApplicable => "n.a.",
            };
            output::line(&format!(
                "proof {}: {state}: {}",
                finding.rule, finding.message
            ));
        }
    }
    let proven = findings.iter().all(|f| f.state == State::Ok);
    Ok(ExitCode::from(u8::from(!proven)))
}

fn start_date(since: Option<&str>) -> Result<Option<i64>, Failure> {
    since
        .map(|day| {
            time::date(day)
                .ok_or_else(|| Failure::usage(format!("--since {day}: not a YYYY-MM-DD date")))
        })
        .transpose()
}

#[derive(Debug, Args)]
pub(crate) struct FlakyArgs {
    /// Only runs from this day on (YYYY-MM-DD, UTC).
    #[arg(long, value_name = "DATE")]
    since: Option<String>,
    /// One JSON object.
    #[arg(long)]
    json: bool,
}

pub(crate) fn flaky(args: &FlakyArgs) -> Result<ExitCode, Failure> {
    let since = start_date(args.since.as_deref())?;
    let disk = Disk {
        root: folder(Path::new("."))?,
    };
    let text = ledger::lines(&disk, DEFAULT_REF)?.unwrap_or_default();
    let records = record::parse(&text);
    let hooks = record::flaky(&records.records, since);
    if args.json {
        json_line(&serde_json::json!({"schema_version": SCHEMA_VERSION, "hooks": hooks}))?;
    } else if hooks.is_empty() {
        output::line("No flaky hooks found.");
    } else {
        for row in hooks {
            let trees: Vec<_> = row.trees.iter().map(|tree| printable(tree)).collect();
            output::line(&format!(
                "{}: count={} lost_s={} trees={}",
                printable(row.hook),
                row.count,
                row.lost_s,
                trees.join(",")
            ));
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Debug, Args)]
pub(crate) struct ShadowArgs {
    /// The checkout whose dev-flow.toml and records are read.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// The days of records a hook needs, first to last.
    #[arg(long, default_value_t = 7)]
    days: u32,
    /// The trees a hook needs on which it would have been skipped, and passed.
    #[arg(long, default_value_t = 10)]
    min_trees: usize,
    /// Only runs from this day on (YYYY-MM-DD, UTC).
    #[arg(long, value_name = "DATE")]
    since: Option<String>,
    /// The notes ref of the records.
    #[arg(long = "ref", default_value = DEFAULT_REF, value_parser = ledger::notes_ref)]
    notes: String,
    /// One JSON object.
    #[arg(long)]
    json: bool,
}

pub(crate) fn shadow(args: &ShadowArgs) -> Result<ExitCode, Failure> {
    let since = start_date(args.since.as_deref())?;
    let disk = Disk {
        root: folder(&args.dir)?,
    };
    let file = flow_of(&disk.root)?;
    let text = ledger::lines(&disk, &args.notes)?.unwrap_or_default();
    let records = record::parse(&text).records;
    let bar = shadow::Bar {
        days: args.days,
        min_trees: args.min_trees,
        since,
    };
    let zone_file = crate::select::zone_file_of(&disk, &file.zones);
    let found = shadow::evidence_with_zones(
        &records,
        &file.zones,
        &file.full_on,
        &file.periodic,
        zone_file.as_ref(),
        bar,
    );
    if args.json {
        json_line(&serde_json::json!({"schema_version": SCHEMA_VERSION, "evidence": found}))?;
    } else {
        output::line(&format!(
            "shadow: {}, map {}, {} runs over {} days",
            if found.ready { "ready" } else { "not ready" },
            found.map,
            found.runs,
            found.days
        ));
        for row in &found.hooks {
            let verdict = if row.why.is_empty() {
                "ready".to_owned()
            } else {
                row.why.join("; ")
            };
            output::line(&printable(&format!(
                "{}: passed={} missed={} unproven={} saved_s={:.1}: {verdict}",
                row.hook,
                row.passed,
                row.missed.len(),
                row.unproven,
                row.saved_s
            )));
        }
    }
    Ok(ExitCode::from(u8::from(!found.ready)))
}

pub(crate) fn stats(args: &StatsArgs) -> Result<ExitCode, Failure> {
    let disk = Disk {
        root: folder(&args.dir)?,
    };
    let since = start_date(args.since.as_deref())?;
    let (code, refs) = disk.git(&[
        "for-each-ref",
        "--format=%(refname:short) %(creatordate:unix)",
        "refs/tags",
    ]);
    if code != 0 {
        return Err(Failure::usage(
            "the tags cannot be read: not a git repository?",
        ));
    }
    let tags = stats::tag_stats(&refs, since, now());
    let rows = args
        .log
        .as_deref()
        .map(|path| {
            std::fs::read(path)
                .map_err(|error| Failure::usage(format!("{}: {error}", path.display())))
        })
        .transpose()?
        .map(|bytes| {
            let mut rows = stats::parse_rows(&String::from_utf8_lossy(&bytes));
            rows.retain(|row| {
                since.is_none_or(|since| row.ts >= since)
                    && args.repo.as_ref().is_none_or(|repo| *repo == row.repo)
            });
            rows
        });
    // The landed history of the default branch; a clone without a remote has only its own.
    let tips = rows.as_ref().map(|_| {
        let history = |from| {
            let (code, out) = disk.git(&["log", from, "--format=%H %T %ct %P", "--"]);
            (code == 0).then_some(out)
        };
        let log = history("origin/HEAD").or_else(|| history("HEAD"));
        stats::tree_tips(log.as_deref().unwrap_or_default())
    });
    let repos = rows
        .as_ref()
        .zip(tips.as_ref())
        .map(|(rows, tips)| stats::per_repo(rows, tips));
    let stages = stats::per_stage(rows.as_deref().unwrap_or_default());
    if args.json {
        json_line(&Report {
            schema_version: SCHEMA_VERSION,
            tags: &tags,
            repos: repos.as_deref(),
            failed_stages: &stages,
        })?;
    } else {
        for line in stats::text(&tags, repos.as_deref(), &stages) {
            output::line(&line);
        }
    }
    Ok(ExitCode::SUCCESS)
}
