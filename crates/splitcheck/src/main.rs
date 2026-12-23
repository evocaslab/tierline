//! `splitcheck [DIR]`: exit 0 nothing new to split, 1 a new or grown unit, 2 it could not be judged.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use serde::Serialize;
use splitcheck::{Config, Finding, ScanError, Tree, record, scan};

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
}

#[derive(Serialize)]
struct Row<'a> {
    schema_version: u64,
    #[serde(flatten)]
    finding: &'a Finding,
    recorded: Option<u64>,
    fail: bool,
}

fn run(args: &Args, out: &mut impl std::io::Write) -> Result<bool, Box<dyn std::error::Error>> {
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
            let line = format!(
                "FAIL {}: {}{was}, limit {}: split it",
                finding.id(),
                finding.measure,
                finding.limit
            );
            // A path of the repository must not write control characters to the terminal.
            writeln!(out, "{}", line.replace(char::is_control, "?"))?;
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
