//! `plan`: inspect `git diff --name-only <base>...HEAD` and select the narrowest safe gate scope(s).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Args;
use serde::Serialize;
use tierline_core::check::Checkout as _;
use tierline_core::plan::{Mode, Plan, Request, plan as compute_plan};

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of};
use crate::output;
use crate::select::checkout_at;

#[derive(Debug, Args)]
pub(crate) struct PlanArgs {
    /// The top folder of the checkout.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// The base ref to diff against (`git diff --name-only <base>...HEAD`).
    #[arg(long)]
    base: String,
    /// Print one JSON object.
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Answer {
    schema_version: u32,
    base: Option<String>,
    head: Option<String>,
    #[serde(flatten)]
    plan: Plan,
}

fn git(disk: &Disk, args: &[&str]) -> Option<String> {
    let (code, out) = disk.git(args);
    (code == 0).then_some(out)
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

pub(crate) fn plan(args: &PlanArgs) -> Result<ExitCode, Failure> {
    let disk = checkout_at(&args.dir)?;
    let file = flow_of(&disk.root)?;

    let head = commit(&disk, "HEAD").ok_or_else(|| Failure::usage("HEAD has no commit"))?;
    let named = commit(&disk, &args.base)
        .ok_or_else(|| Failure::usage(format!("unknown base: {}", args.base)))?;
    let merge_base = git(&disk, &["merge-base", &named, &head])
        .ok_or_else(|| Failure::usage(format!("no merge base of {} and HEAD", args.base)))?
        .split_whitespace()
        .next()
        .map(str::to_owned);

    let range = format!("{named}...{head}");
    let diff_out = git(
        &disk,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-relative",
            &range,
            "--",
        ],
    )
    .ok_or_else(|| Failure::usage("git diff failed"))?;

    let changed_paths: Vec<String> = diff_out
        .split_terminator('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect();

    let computed = compute_plan(&Request {
        scopes: &file.gate.scopes,
        full_command: file
            .tiers
            .get("T2")
            .map(String::as_str)
            .filter(|command| *command != "none"),
        changed_paths: &changed_paths,
    });
    // An empty command list reads as "nothing has to run", so a full plan must never have one.
    if computed.mode == Mode::Full && computed.commands.is_empty() {
        return Err(Failure::usage(
            "the full gate is needed and dev-flow.toml names no [tiers] T2 command",
        ));
    }

    if args.json {
        let answer = Answer {
            schema_version: SCHEMA_VERSION,
            base: merge_base,
            head: Some(head),
            plan: computed,
        };
        let line =
            serde_json::to_string(&answer).map_err(|error| Failure::usage(error.to_string()))?;
        output::line(&line);
    } else {
        print_plain(&computed);
    }

    Ok(ExitCode::SUCCESS)
}

fn print_plain(plan: &Plan) {
    let mode = match plan.mode {
        Mode::Scoped => "scoped",
        Mode::Full => "full",
    };
    output::line(&format!("mode: {mode}"));
    if let Some(scope) = &plan.scope {
        output::line(&format!("scope: {scope}"));
    } else if !plan.scopes.is_empty() {
        let names: Vec<&str> = plan.scopes.iter().map(|s| s.name.as_str()).collect();
        output::line(&format!("scopes: {}", names.join(", ")));
    }
    if let Some(reason) = &plan.reason {
        output::line(&format!("reason: {reason}"));
    }
    if !plan.commands.is_empty() {
        output::line("commands:");
        for cmd in &plan.commands {
            output::line(&format!("  {cmd}"));
        }
    }
    if !plan.explanations.is_empty() {
        output::line("paths:");
        for item in &plan.explanations {
            output::line(&format!(
                "  {} -> {} ({})",
                tierline_core::text::printable(&item.path),
                item.scope,
                tierline_core::text::printable(&item.why),
            ));
        }
    }
}
