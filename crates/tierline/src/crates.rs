//! `crates`: the size and module-cycle report of a repo's cargo packages.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Args;
use tierline_core::crates::{CrateReport, Limits, report};
use tierline_core::text::printable;

use crate::checkout::Disk;
use crate::commands::{Failure, SCHEMA_VERSION, flow_of};
use crate::output;

#[derive(Debug, Args)]
pub(crate) struct CratesArgs {
    /// The checkout to read.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// Lines in a package's src [default: 30000].
    #[arg(long, value_name = "N")]
    max_src_lines: Option<u64>,
    /// Integration-test binaries of a package [default: 1].
    #[arg(long, value_name = "N")]
    max_test_binaries: Option<u64>,
    /// Modules that may use each other; 1 refuses any cycle [default: no limit].
    #[arg(long, value_name = "N")]
    max_cycle_modules: Option<u64>,
    /// One JSON object per package.
    #[arg(long)]
    json: bool,
}

/// The printed lines of one package: its numbers, its cycles, then a `FAIL` line per broken limit.
fn lines(found: &CrateReport) -> Vec<String> {
    let mut lines = vec![format!(
        "{} ({}): {} src lines, {} test binaries, {} module cycles",
        found.name,
        found.dir,
        found.src_lines,
        found.test_binaries,
        found.cycles.len()
    )];
    lines.extend(
        found
            .cycles
            .iter()
            .map(|cycle| format!("  cycle of {}: {}", cycle.len(), cycle.join(", "))),
    );
    if !found.unparsed.is_empty() {
        lines.push(format!("  not parsed: {}", found.unparsed.join(", ")));
    }
    lines.extend(
        found
            .breaches
            .iter()
            .map(|breach| format!("FAIL {}: {breach}", found.name)),
    );
    lines
}

pub(crate) fn crates(args: &CratesArgs) -> Result<ExitCode, Failure> {
    let file = flow_of(&args.dir)?;
    let mut limits = Limits {
        all: file.crate_limits,
        package: file.crate_overrides,
    };
    limits.all.max_src_lines = args.max_src_lines.or(limits.all.max_src_lines);
    limits.all.max_test_binaries = args.max_test_binaries.or(limits.all.max_test_binaries);
    limits.all.max_cycle_modules = args.max_cycle_modules.or(limits.all.max_cycle_modules);
    let disk = Disk {
        root: args.dir.clone(),
    };
    let found = report(&disk, &limits).map_err(Failure::usage)?;
    for package in &found {
        if args.json {
            let mut object =
                serde_json::to_value(package).map_err(|error| Failure::usage(error.to_string()))?;
            if let Some(fields) = object.as_object_mut() {
                fields.insert("schema_version".to_owned(), SCHEMA_VERSION.into());
            }
            output::line(&object.to_string());
        } else {
            for line in lines(package) {
                output::line(&printable(&line));
            }
        }
    }
    let broken = found.iter().any(|package| !package.breaches.is_empty());
    Ok(ExitCode::from(u8::from(broken)))
}
