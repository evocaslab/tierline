//! `run --fix`: what a hook rewrote, seen as the difference of two trees of the work tree.

use crate::checkout::Disk;
use crate::commands::Failure;
use tierline_core::check::Checkout as _;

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
