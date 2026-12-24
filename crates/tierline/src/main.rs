//! `tierline`: the one binary. Parse the arguments and run one subcommand.

mod branches;
mod checkout;
mod ci;
mod commands;
mod fix;
mod init;
mod ledger;
mod limited;
mod load;
mod locks;
mod output;
mod plan;
mod records;
mod report;
mod run;
mod select;
mod shard;
mod tail;
mod tree;
mod version;
mod waits;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Check a repo's development-flow tiers, budgets and gate wiring. Works offline.
#[derive(Debug, Parser)]
#[command(name = "tierline", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check one repo against the development flow; exit 1 with one line per broken rule.
    Check(commands::CheckArgs),
    /// List every rule of `check` and whether the repo has it on.
    Rules(commands::RulesArgs),
    /// Print the catalogue entry of one rule: what, why, a bad and a good example, the fix.
    Explain(commands::ExplainArgs),
    /// Write the smallest setup that passes `check` into a git repository that has none of it.
    Init(init::InitArgs),
    /// Write .github/workflows/tierline.yml from dev-flow.toml; with --check, exit 1 when it is not current.
    Ci(ci::CiArgs),
    /// Name the hooks that the changes since a base need, and the commands that run them (one JSON object).
    Select(select::SelectArgs),
    /// Select the narrowest safe gate scope(s) for the diff since a base, and explain why.
    Plan(plan::PlanArgs),
    /// Split the hooks into shards by their measured seconds (one JSON object). Runs no hook.
    Shard(shard::ShardArgs),
    /// Run the hooks of a tier one by one, stop at the first red or at twice the limit, and record the result.
    Run(run::RunArgs),
    /// Keep tier records as git notes: add, check, merge. Fetch and push are the caller's.
    #[command(subcommand)]
    Record(ledger::Action),
    /// Print the time limit of a tier, in seconds.
    Budget {
        /// commit (T0), landing (T2), release or nightly.
        tier: String,
        /// The repo folder.
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// One JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Print every `[placement."<action>"]` row of dev-flow.toml, one line per action.
    Placement {
        /// The repo folder.
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// One JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Print `offline` of dev-flow.toml: true or false.
    Offline {
        /// The repo folder.
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// One JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Print the `prepare` command lines of dev-flow.toml, one per line.
    Prepare {
        /// The repo folder.
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// One JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Read a version the repository declares in versions.yaml.
    #[command(subcommand)]
    Version(version::Action),
    /// Prove the flow is followed: conditions, each ok, fail or unknown; exit 1 unless all are ok.
    Proof(report::ProofArgs),
    /// How often the repo releases and, with a ship log, how fast branches land.
    Stats(report::StatsArgs),
    /// Report hooks that failed and later passed on the same tree.
    Flaky(report::FlakyArgs),
    /// Report what the records of shadow mode prove about each zoned hook; exit 1 unless all may be enforced.
    Shadow(report::ShadowArgs),
    /// Did the work land? Fetch origin, then check each commit or branch and the primary checkout; exit 1 on a failure.
    Landed(branches::LandedArgs),
    /// List merged agent branches (feat/ fix/ chore/ docs/); delete them only with --delete.
    Branches(branches::BranchesArgs),
    /// Print one page for a coding agent: commands, flags, exit codes and the JSON shapes.
    AgentHelp,
    /// Used by `time`: start a session, then become the command.
    #[cfg(unix)]
    #[command(hide = true)]
    NewSession {
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
    /// Run a command and stop it, with all it started, over twice the tier's time limit (exit 124).
    Time(commands::TimeArgs),
    /// Fail on any backlog item file (docs/backlog/B-*.md), for a repo whose items live elsewhere.
    BacklogFiles {
        /// Paths to check (the hook passes them).
        files: Vec<String>,
        /// Also check the files staged in git.
        #[arg(long)]
        staged: bool,
    },
}

fn main() -> ExitCode {
    let done = match Cli::parse().command {
        Command::Check(args) => commands::check(&args),
        Command::Rules(args) => commands::rules(&args),
        Command::Explain(args) => commands::explain(&args),
        Command::Init(args) => init::init(&args),
        Command::Ci(args) => ci::ci(&args),
        Command::Select(args) => select::select(&args),
        Command::Plan(args) => plan::plan(&args),
        Command::Shard(args) => shard::shard(&args),
        Command::Run(args) => run::run(&args),
        Command::Record(action) => ledger::record(&action),
        Command::Version(action) => version::version(&action),
        Command::Proof(args) => report::proof(&args),
        Command::Stats(args) => report::stats(&args),
        Command::Flaky(args) => report::flaky(&args),
        Command::Shadow(args) => report::shadow(&args),
        Command::Landed(args) => branches::landed(&args),
        Command::Branches(args) => branches::branches(&args),
        Command::AgentHelp => Ok(commands::agent_help()),
        Command::Budget { tier, dir, json } => commands::budget(&tier, &dir, json),
        Command::Placement { dir, json } => commands::placement(&dir, json),
        Command::Offline { dir, json } => commands::offline(&dir, json),
        Command::Prepare { dir, json } => commands::prepare(&dir, json),
        Command::Time(args) => commands::time(&args),
        #[cfg(unix)]
        Command::NewSession { command } => Err(limited::in_new_session(&command)),
        Command::BacklogFiles { files, staged } => commands::backlog_files(files, staged),
    };
    done.unwrap_or_else(|failure| {
        // A message may quote a path or what `git` said; its own line breaks stay.
        let lines: Vec<String> = failure
            .message
            .lines()
            .map(tierline_core::text::printable)
            .collect();
        output::error(&format!("tierline: {}", lines.join("\n")));
        ExitCode::from(failure.code)
    })
}
