//! `run --fix`: declared safe autofixers and what a hook rewrote, seen as the difference of two trees of the
//! work tree.

use std::collections::BTreeSet;
use std::process::{Command, Output};
use std::time::Duration;

use crate::checkout::Disk;
use crate::commands::Failure;
use crate::output;
use crate::tree::output_within;
use tierline_core::check::Checkout as _;
use tierline_core::text::printable;

/// The tree of the work tree as it is now, untracked files that are not ignored included. It is built on a copy of
/// the index: what is staged stays as it is.
pub(crate) fn snapshot(disk: &Disk) -> Result<String, Failure> {
    let failed = || Failure::usage("--fix cannot read the work tree with git");
    let (code, out) = disk.git(&["rev-parse", "--git-path", "index"]);
    if code != 0 {
        return Err(failed());
    }
    let folder = tempfile::tempdir().map_err(|error| Failure::usage(error.to_string()))?;
    let index = folder.path().join("index");
    // a repo with nothing staged yet has no index
    let real = disk.root.join(out.trim_end_matches('\n'));
    if real.exists() {
        std::fs::copy(&real, &index).map_err(|error| Failure::usage(error.to_string()))?;
    }
    if disk.git_on(&index, &["add", "--all"]).0 != 0 {
        return Err(failed());
    }
    let (code, tree) = disk.git_on(&index, &["write-tree"]);
    if code != 0 {
        return Err(failed());
    }
    Ok(tree.trim_end().to_owned())
}

/// The paths that differ between two snapshots.
pub(crate) fn changed(disk: &Disk, before: &str, after: &str) -> Result<Vec<String>, Failure> {
    if before == after {
        return Ok(Vec::new());
    }
    let (code, out) = disk.git(&[
        "diff-tree",
        "-r",
        "-z",
        "--name-only",
        "--no-renames",
        before,
        after,
    ]);
    if code != 0 {
        return Err(Failure::usage("--fix cannot list what a hook changed"));
    }
    Ok(out
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

fn failure_detail(done: &Output) -> String {
    let stderr = String::from_utf8_lossy(&done.stderr);
    let stdout = String::from_utf8_lossy(&done.stdout);
    let text = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    let line = text.lines().next().unwrap_or_default().trim();
    printable(line)
}

/// Run declared `[fix]` commands for `tier` in `disk.root` before tier checks, returning the paths they changed.
pub(crate) fn run_declared(
    disk: &Disk,
    tier: &str,
    cmds: &[String],
    timeout: Duration,
) -> Result<BTreeSet<String>, Failure> {
    if cmds.is_empty() {
        output::line(&format!(
            "fix: no fix commands declared for {}",
            printable(tier)
        ));
        return Ok(BTreeSet::new());
    }
    let before = snapshot(disk)?;
    for cmd in cmds {
        output::line(&format!("fix: {}", printable(cmd)));
        let mut command = if cfg!(windows) {
            let mut shell = Command::new("cmd");
            shell.args(["/C", cmd]);
            shell
        } else {
            let mut shell = Command::new("sh");
            shell.args(["-c", cmd]);
            shell
        };
        command.current_dir(&disk.root);
        let done = output_within(&mut command, timeout).map_err(|error| Failure {
            message: format!("fix command failed ({error}): {}", printable(cmd)),
            code: 1,
        })?;
        if !done.status.success() {
            let detail = failure_detail(&done);
            let exit = done
                .status
                .code()
                .map_or_else(|| "signal".to_owned(), |code| format!("exit {code}"));
            let suffix = if detail.is_empty() {
                String::new()
            } else {
                format!(": {detail}")
            };
            return Err(Failure {
                message: format!("fix command failed ({exit}): {}{suffix}", printable(cmd)),
                code: 1,
            });
        }
    }
    let after = snapshot(disk)?;
    Ok(changed(disk, &before, &after)?.into_iter().collect())
}
