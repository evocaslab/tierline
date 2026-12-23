//! `splitcheck [DIR]`: exit 0 nothing new to split, 1 a new or grown unit, 2 it could not be judged.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use serde::Serialize;
use splitcheck::{Config, Finding, Pair, ScanError, Tree, co_change, record, scan};

/// The version of the JSON objects.
const SCHEMA_VERSION: u64 = 1;
/// The config of a repository, when `--config` names none.
const CONFIG: &str = "splitcheck.toml";

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Name what is big enough to split; fail on a new or a grown one"
)]
struct Args {
    /// The checkout to read.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// Limits and baseline [default: DIR/splitcheck.toml when it is there].
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
    /// Write what is over a limit now as the baseline of the config file and exit 0.
    #[arg(long)]
    record: bool,
    /// One JSON object per unit over a limit.
    #[arg(long)]
    json: bool,
    /// Instead of the check, report the N strongest pairs of files of different modules that change together.
    #[arg(long, value_name = "N", num_args = 0..=1, default_missing_value = "20")]
    co_change: Option<usize>,
}

#[derive(Serialize)]
struct PairRow<'a> {
    schema_version: u64,
    #[serde(flatten)]
    pair: &'a Pair,
}

#[derive(Serialize)]
struct Row<'a> {
    schema_version: u64,
    #[serde(flatten)]
    finding: &'a Finding,
    recorded: Option<u64>,
    fail: bool,
}

/// A path of the repository must not write control characters to the terminal.
fn printable(line: &str) -> String {
    line.replace(char::is_control, "?")
}

fn report(
    args: &Args,
    count: usize,
    out: &mut impl std::io::Write,
) -> Result<(), Box<dyn std::error::Error>> {
    for pair in co_change(&Tree::open(&args.dir)?)?.iter().take(count) {
        if args.json {
            let row = PairRow {
                schema_version: SCHEMA_VERSION,
                pair,
            };
            writeln!(out, "{}", serde_json::to_string(&row)?)?;
        } else {
            let line = format!(
                "co-change {:.0}% {}x {} <-> {}",
                pair.share * 100.0,
                pair.together,
                pair.a,
                pair.b
            );
            writeln!(out, "{}", printable(&line))?;
        }
    }
    Ok(())
}

fn run(args: &Args, out: &mut impl std::io::Write) -> Result<bool, Box<dyn std::error::Error>> {
    if let Some(count) = args.co_change {
        report(args, count, out)?;
        return Ok(false);
    }
    let path = args.config.clone().unwrap_or_else(|| args.dir.join(CONFIG));
    let loaded = Config::load(&path)?;
    // A config the caller names and that is not there would judge by other limits than meant.
    if loaded.is_none() && args.config.is_some() && !args.record {
        return Err(ScanError::Config(format!("{}: no such file", path.display())).into());
    }
    let config = loaded.unwrap_or_default();
    let found = scan(&Tree::open(&args.dir)?, &config)?;
    if args.record {
        record(&path, &found)?;
        writeln!(out, "recorded {} units in {}", found.len(), path.display())?;
        return Ok(false);
    }
    let baseline = config.baseline.as_ref();
    let mut failed = 0_usize;
    for finding in &found {
        let fail = finding.fails(baseline);
        failed += usize::from(fail);
        let recorded = baseline.and_then(|units| units.get(&finding.id()).copied());
        if args.json {
            let row = Row {
                schema_version: SCHEMA_VERSION,
                finding,
                recorded,
                fail,
            };
            writeln!(out, "{}", serde_json::to_string(&row)?)?;
        } else if fail {
            let was = recorded.map_or_else(String::new, |old| format!(", recorded {old}"));
            let fix = match finding.unit {
                "cycle" | "crate-cycle" => format!("break it: {}", finding.detail),
                "forbidden" => format!("remove it: {}", finding.detail),
                "unparsed" => "it cannot be read".to_owned(),
                _ => "split it".to_owned(),
            };
            let line = format!(
                "FAIL {}: {}{was}, limit {}: {fix}",
                finding.id(),
                finding.measure,
                finding.limit
            );
            writeln!(out, "{}", printable(&line))?;
        }
    }
    if !args.json {
        writeln!(out, "{} over a limit, {failed} new or grown", found.len())?;
    }
    Ok(failed > 0)
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args, &mut std::io::stdout().lock()) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::FAILURE,
        Err(error) => {
            // Nothing is left to do when stderr is closed: the exit code still says it.
            drop(writeln!(std::io::stderr(), "splitcheck: {error}"));
            ExitCode::from(2)
        }
    }
}
