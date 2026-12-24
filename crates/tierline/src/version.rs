//! `tierline version release`: the released version a repository declares, read from git at a ref.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use tierline_core::check::Checkout;
use tierline_core::release::{self, DECLARATION, Source};

use crate::checkout::Disk;
use crate::commands::Failure;
use crate::output;

#[derive(Debug, Subcommand)]
pub(crate) enum Action {
    /// Print the version of the `release` part of versions.yaml; exit 1 when there is none to read.
    Release {
        /// The repo folder.
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// The commit or branch to read; the working tree is not looked at.
        #[arg(long = "ref", default_value = "origin/main")]
        at: String,
    },
}

/// A version that cannot be read: exit 1.
fn missing(message: impl Into<String>) -> Failure {
    Failure {
        message: message.into(),
        code: 1,
    }
}

fn released(disk: &Disk, at: &str) -> Result<String, Failure> {
    let show = |path: &str| {
        let (code, out) = disk.git(&["show", &format!("{at}:{path}")]);
        (code == 0).then_some(out)
    };
    let declaration = show(DECLARATION).ok_or_else(|| {
        missing(format!(
            "no {DECLARATION} at {at} in {}",
            disk.root.display()
        ))
    })?;
    let file = |path: &str| show(path).ok_or_else(|| missing(format!("{path}: not found at {at}")));
    let read = match release::declared(&declaration).map_err(|why| missing(why.to_string()))? {
        Source::Key { file: path, key } => release::at_key(&path, &key, &file(&path)?),
        Source::Pattern {
            file: path,
            pattern,
        } => release::at_pattern(&path, &pattern, &file(&path)?),
        Source::Folder {
            dir,
            glob,
            files,
            head,
        } => {
            let folder = format!("{}/", dir.trim_end_matches('/'));
            let (_, listing) = disk.git(&["ls-tree", "--name-only", at, "--", &folder]);
            let names = listing
                .lines()
                .map(|path| path.rsplit_once('/').map_or(path, |(_, name)| name));
            release::newest(names, &dir, &glob, &files, head)
        }
    };
    read.map_err(|why| missing(format!("{why} (at {at})")))
}

pub(crate) fn version(action: &Action) -> Result<ExitCode, Failure> {
    let Action::Release { dir, at } = action;
    // git would take such a value for an option.
    if at.starts_with('-') {
        return Err(Failure::usage(format!("{at} is not a ref")));
    }
    if !dir.is_dir() {
        return Err(Failure::usage(format!("{} is not a folder", dir.display())));
    }
    let disk = Disk { root: dir.clone() };
    output::line(&released(&disk, at)?);
    Ok(ExitCode::SUCCESS)
}
