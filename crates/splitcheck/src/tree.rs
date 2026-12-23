//! The files of a checkout, read through `git`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::ScanError;

/// Folders whose files are not written here.
const FOREIGN_DIRS: [&str; 8] = [
    "dist",
    "fixtures",
    "generated",
    "node_modules",
    "testdata",
    "third_party",
    "vendor",
    "vendored",
];
const FOREIGN_SUFFIXES: [&str; 6] = [
    ".d.ts", ".gen.js", ".gen.py", ".gen.rs", ".gen.ts", ".min.js",
];
/// Words in the first lines of a file that say it is generated or copied, lower case.
const FOREIGN_HEADERS: [&str; 5] = [
    "@generated",
    "auto-generated",
    "do not edit",
    "vendored by",
    "vendored from",
];
const HEADER_LINES: usize = 5;

/// A checkout: its folder and its tracked and new, not ignored files.
#[derive(Debug)]
pub struct Tree {
    root: PathBuf,
    files: Vec<String>,
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command
        // The repository under check must not name a program for git to start.
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null());
    // A hook's GIT_* variables would point git at the caller's repository.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let done = command.output().ok()?;
    done.status
        .success()
        .then(|| String::from_utf8_lossy(&done.stdout).into_owned())
}

impl Tree {
    /// List the files of the checkout at `root`.
    ///
    /// # Errors
    ///
    /// When `git` cannot list them.
    pub fn open(root: &Path) -> Result<Self, ScanError> {
        let listed = git(
            root,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ],
        )
        .ok_or_else(|| ScanError::Git(root.display().to_string()))?;
        let mut files: Vec<String> = listed
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect();
        files.sort_unstable();
        files.dedup();
        Ok(Self {
            root: root.to_owned(),
            files,
        })
    }

    /// The paths, sorted.
    #[must_use]
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// The text of a file, invalid UTF-8 replaced; `None` for a deleted one and for a symlink.
    #[must_use]
    pub fn read(&self, path: &str) -> Option<String> {
        let full = self.root.join(path);
        if full.is_symlink() {
            return None;
        }
        // omma:ignore rust-fs-dynamic-path read-only, of files the repository under check names, as the user
        std::fs::read(full)
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Whether a file is written by hand here, as far as its path, first lines and attributes say.
    #[must_use]
    pub fn hand_written(&self, path: &str, text: &str) -> bool {
        !Self::foreign(path, text) && !self.marked_generated(path)
    }

    /// Whether the path or the first lines of a file say it is generated or copied.
    pub(crate) fn foreign(path: &str, text: &str) -> bool {
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
        let foreign_path = folders
            .split('/')
            .any(|folder| FOREIGN_DIRS.contains(&folder))
            || FOREIGN_SUFFIXES.iter().any(|suffix| name.ends_with(suffix));
        let foreign_header = text.lines().take(HEADER_LINES).any(|line| {
            let line = line.to_ascii_lowercase();
            FOREIGN_HEADERS.iter().any(|word| line.contains(word))
        });
        foreign_path || foreign_header
    }

    /// The paths each commit changed, commits separated by NUL.
    pub(crate) fn history(&self) -> Result<String, ScanError> {
        git(
            &self.root,
            &[
                "-c",
                "core.quotepath=false",
                "log",
                "--no-merges",
                "--no-renames",
                "--name-only",
                "--format=%x00",
            ],
        )
        .ok_or_else(|| ScanError::Git(self.root.display().to_string()))
    }

    fn marked_generated(&self, path: &str) -> bool {
        git(
            &self.root,
            &["check-attr", "-z", "linguist-generated", "--", path],
        )
        .is_some_and(|out| {
            out.split('\0')
                .nth(2)
                .is_some_and(|value| value == "set" || value == "true")
        })
    }
}
