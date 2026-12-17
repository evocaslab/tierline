//! `shard`: read the hook config and the times file and let the core place the hooks.

use std::num::{NonZeroU32, NonZeroUsize};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Args;
use serde::Serialize;
use tierline_core::shard::{self, Plan, Request, read_times};

use crate::commands::{Failure, SCHEMA_VERSION};
use crate::report::json_line;
use crate::select::{Program, Stage, checkout_at, files_of, stage_names};

#[derive(Debug, Args)]
pub(crate) struct ShardArgs {
    /// The top folder of the checkout.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// JSON lines {"hook","s","cores"}: the seconds and cores of each hook id.
    #[arg(long)]
    times: PathBuf,
    /// The number of shards; without it the fewest that meet --budget.
    #[arg(long, required_unless_present = "budget")]
    shards: Option<NonZeroUsize>,
    /// The seconds the run may take.
    #[arg(long, value_parser = budget_seconds)]
    budget: Option<f64>,
    /// The cores of the machine that runs the shards.
    #[arg(long)]
    cores: NonZeroU32,
    /// A stage of the gate (repeatable); without it pre-commit and pre-push.
    #[arg(long = "stage", value_enum)]
    stages: Vec<Stage>,
    /// The program of the printed commands.
    #[arg(long, value_enum, default_value_t = Program::Prek)]
    runner: Program,
    /// Hooks left out: `skipped` of `select`.
    #[arg(long, num_args = 0.., value_name = "ID")]
    deferred: Vec<String>,
}

fn budget_seconds(text: &str) -> Result<f64, &'static str> {
    text.parse()
        .ok()
        .filter(|seconds: &f64| seconds.is_finite() && *seconds > 0.0)
        .ok_or("not a number of seconds above 0")
}

#[derive(Serialize)]
struct Answer {
    schema_version: u32,
    #[serde(flatten)]
    plan: Plan,
}

pub(crate) fn shard(args: &ShardArgs) -> Result<ExitCode, Failure> {
    let disk = checkout_at(&args.dir)?;
    let at = args.times.display();
    let text = std::fs::read_to_string(&args.times)
        .map_err(|error| Failure::usage(format!("{at}: {error}")))?;
    let times = read_times(&text).map_err(|why| Failure::usage(format!("{at}: {why}")))?;
    let files = files_of(&disk)?;
    let stages = stage_names(&args.stages);
    let plan = shard::shard(&Request {
        config: files.config.as_deref(),
        files: &files.all,
        times: &times,
        shards: args.shards,
        budget_s: args.budget,
        cores: args.cores,
        stages: &stages,
        runner: args.runner.runner(),
        deferred: &args.deferred,
    })
    .map_err(Failure::usage)?;
    json_line(&Answer {
        schema_version: SCHEMA_VERSION,
        plan,
    })?;
    Ok(ExitCode::SUCCESS)
}
