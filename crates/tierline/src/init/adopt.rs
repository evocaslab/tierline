//! Preview or apply adoption without rewriting the existing YAML.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Args;
use tierline_core::check::{Adoption, adoption};
use tierline_core::flow::FILE;

use super::{refused, require_root, taken, write_new};
use crate::checkout::Disk;
use crate::commands::Failure;
use crate::output;

#[derive(Debug, Args)]
pub(crate) struct AdoptArgs {
    /// The root of a git repository.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// Preview the changes (default).
    #[arg(long, conflicts_with = "write")]
    dry_run: bool,
    /// Create dev-flow.toml and append the hook when safe.
    #[arg(long)]
    write: bool,
}

fn flow(plan: &Adoption) -> String {
    let mut text = String::new();
    for line in include_str!("dev-flow.standard.toml.in").lines() {
        if (plan.has_page && line.contains("rule = \"agents\""))
            || (plan.has_model && line.contains("rule = \"diagram\""))
        {
            continue;
        }
        if line.starts_with("T0 =") && plan.commit_hooks == 0 {
            text.push_str("T0 = \"none\"");
        } else if line.starts_with("T2 =") {
            let Some(recipe) = plan.landing else {
                continue;
            };
            text.push_str("T2 = \"just ");
            text.push_str(recipe);
            text.push('"');
        } else {
            text.push_str(line);
        }
        text.push('\n');
    }
    text.replace("@KIND@", &plan.kind)
        .replace("@VERSION@", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn adopt(args: &AdoptArgs) -> Result<ExitCode, Failure> {
    require_root(&args.dir)?;
    let path = args.dir.join(FILE);
    if taken(&path)? {
        return Err(refused(format!("{FILE} already exists")));
    }
    let disk = Disk {
        root: args
            .dir
            .canonicalize()
            .map_err(|e| refused(e.to_string()))?,
    };
    let mut snippet = include_str!("pre-commit.yaml")
        .trim_start_matches("repos:\n")
        .replace("@VERSION@", env!("CARGO_PKG_VERSION"));
    // The repository may default to push or manual hooks.
    snippet.push_str("        stages: [pre-commit]\n");
    let plan = adoption(&disk, &snippet).map_err(refused)?;
    output::line(&format!(
        "T0: existing commit-stage hooks: {}",
        plan.commit_hooks
    ));
    if let Some(recipe) = plan.landing {
        output::line(&format!("T2: just {recipe}"));
    } else {
        output::line("T2: no q-check, check, gate or ci recipe found; set T2 by hand");
    }
    let content = flow(&plan);
    let config = disk.root.join(plan.path);
    let append = plan.append.as_ref().filter(|_| !config.is_symlink());
    if args.write {
        write_new(&path, &content).map_err(|e| refused(format!("{FILE}: {e}")))?;
        output::line(&format!("wrote {FILE}"));
    } else {
        output::line(&format!("would write {FILE}:\n{content}"));
    }
    let name = plan.path;
    if plan.installed {
        output::line(&format!("{name} already has a dev-flow hook"));
    } else if let Some(suffix) = append {
        if args.write {
            std::fs::OpenOptions::new()
                .append(true)
                .open(config)
                .and_then(|mut file| file.write_all(suffix.as_bytes()))
                .map_err(|e| refused(format!("{name}: {e}")))?;
            output::line(&format!("appended dev-flow to {name}"));
        } else {
            output::line(&format!("would append to {name}:\n{suffix}"));
        }
    } else {
        output::line(&format!(
            "add this item under repos in {name} by hand:\n{snippet}"
        ));
    }
    Ok(ExitCode::SUCCESS)
}
