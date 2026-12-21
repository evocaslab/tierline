//! `ci`: write `.github/workflows/tierline.yml` from `dev-flow.toml`, or say that it is not current.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use tierline_core::ci::{CiError, HEADER, SETUP, WORKFLOW, workflow};
use tierline_core::flow::FILE;

use crate::checkout;
use crate::commands::Failure;
use crate::output;

#[derive(Debug, Args)]
pub(crate) struct CiArgs {
    /// The root of the repository.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// Write nothing; exit 1 when the workflow is not what dev-flow.toml gives.
    #[arg(long)]
    check: bool,
}

fn refused(message: String) -> Failure {
    Failure { message, code: 1 }
}

/// The text of a file that may not be there.
fn read(dir: &Path, name: &str) -> Result<Option<String>, Failure> {
    checkout::read_strict(&dir.join(name))
        .map(|read| read.map_err(|error| Failure::usage(format!("{name}: {error}"))))
        .transpose()
}

pub(crate) fn ci(args: &CiArgs) -> Result<ExitCode, Failure> {
    let dir = &args.dir;
    let Some(content) = read(dir, FILE)? else {
        return Err(Failure::usage(format!("no {FILE} in {}", dir.display())));
    };
    let wanted = workflow(&content, dir.join(SETUP).is_file()).map_err(|error| match error {
        CiError::Flow(error) => refused(error.to_string()),
        CiError::Refused(why) => refused(format!("ci: {why}")),
    })?;
    let found = read(dir, WORKFLOW)?;
    // A checkout with `core.autocrlf` has the same file with other line ends.
    let current = found
        .as_ref()
        .is_some_and(|text| text.replace("\r\n", "\n") == wanted);
    if args.check {
        if current {
            output::line(&format!("{WORKFLOW} is current"));
            return Ok(ExitCode::SUCCESS);
        }
        let how = if found.is_some() {
            "differs from dev-flow.toml"
        } else {
            "is missing"
        };
        return Err(refused(format!("ci: {WORKFLOW} {how}: run `tierline ci`")));
    }
    if current {
        output::line(&format!("{WORKFLOW} is current"));
        return Ok(ExitCode::SUCCESS);
    }
    if found.is_some_and(|text| !text.starts_with(HEADER)) {
        return Err(refused(format!(
            "ci: {WORKFLOW} was not written by `tierline ci`: move it away first"
        )));
    }
    let path = dir.join(WORKFLOW);
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, wanted))
        .map_err(|error| Failure::usage(format!("{WORKFLOW}: {error}")))?;
    output::line(&format!("wrote {WORKFLOW}"));
    Ok(ExitCode::SUCCESS)
}
