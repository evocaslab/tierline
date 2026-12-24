//! A checkout on disk and the programs run in it: `git`, and `pgrep` for the running gates.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::limit::output_within;

/// Seconds one call may take; `GITLANDED_TOOL_TIMEOUT` sets another.
const TOOL_TIMEOUT: u64 = 600;
/// The code of a call over that time.
const TIMED_OUT: i32 = 124;
/// The caller's ways to sign in to a remote. They name no repository, so a network call may keep them.
const SIGN_IN: [&str; 4] = [
    "GIT_SSH_COMMAND",
    "GIT_SSH",
    "GIT_SSH_VARIANT",
    "GIT_ASKPASS",
];
/// A fetch starts `git`'s maintenance, which prunes worktree records and with them a `HEAD` nothing else names.
const NO_MAINTENANCE: [&str; 4] = ["-c", "maintenance.auto=false", "-c", "gc.auto=0"];
/// The lines of an error output that a failure message repeats.
const SAID: usize = 8;

/// A repository folder.
#[derive(Debug)]
pub(crate) struct Repo {
    pub root: PathBuf,
}

/// A `git` call that did not succeed.
#[derive(Debug)]
pub(crate) struct Refused {
    pub code: i32,
    /// The last lines `git` wrote to its error output.
    pub said: Vec<String>,
}

/// The repository's own config must not name a program for git to start. `log.showSignature` would start the
/// `gpg.program` of that config for every signed commit.
fn git_args(args: &[&str]) -> Vec<OsString> {
    [
        "-c",
        "core.fsmonitor=false",
        "-c",
        "log.showSignature=false",
    ]
    .iter()
    .chain(args)
    .map(OsString::from)
    .collect()
}

fn tool_timeout() -> Duration {
    std::env::var("GITLANDED_TOOL_TIMEOUT")
        .ok()
        .and_then(|text| text.parse::<f64>().ok())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .unwrap_or_else(|| Duration::from_secs(TOOL_TIMEOUT))
}

/// A command in `cwd` without the caller's `GIT_*` variables, identity ones aside.
fn command(program: &str, args: &[OsString], cwd: &Path) -> Command {
    // omma:ignore rust-command-dynamic the program is git or pgrep, with no shell
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).stdin(Stdio::null());
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        let identity = text.starts_with("GIT_AUTHOR_") || text.starts_with("GIT_COMMITTER_");
        if text.starts_with("GIT_") && !identity {
            command.env_remove(name);
        }
    }
    command
}

/// Exit code, standard output and error output; 127 when it cannot run, 124 over the time limit.
fn finish(command: &mut Command) -> (i32, String, String) {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match output_within(command, tool_timeout()) {
        Ok(done) => (
            done.status.code().unwrap_or(127),
            text(&done.stdout),
            text(&done.stderr),
        ),
        Err(error) if error.kind() == ErrorKind::TimedOut => {
            (TIMED_OUT, String::new(), error.to_string())
        }
        Err(error) => (127, String::new(), error.to_string()),
    }
}

/// Exit code and standard output of a program run in `cwd`.
pub(crate) fn run(program: &str, args: &[OsString], cwd: &Path) -> (i32, String) {
    let (code, out, _) = finish(&mut command(program, args, cwd));
    (code, out)
}

impl Repo {
    /// Exit code and standard output of `git`; 127 when it cannot run.
    pub(crate) fn git(&self, args: &[&str]) -> (i32, String) {
        run("git", &git_args(args), &self.root)
    }

    /// A `git` call that changes something or asks a remote: it says why it failed, signs in as the caller does, and
    /// never waits at a prompt of `git`. `git` runs no maintenance after it.
    pub(crate) fn git_action(&self, args: &[&str]) -> Result<String, Refused> {
        let args = [&NO_MAINTENANCE[..], args].concat();
        let mut command = command("git", &git_args(&args), &self.root);
        for name in SIGN_IN {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command.env("GIT_TERMINAL_PROMPT", "0");
        let (code, out, err) = finish(&mut command);
        if code == 0 {
            return Ok(out);
        }
        let lines: Vec<&str> = err.lines().filter(|line| !line.trim().is_empty()).collect();
        let said = lines[lines.len().saturating_sub(SAID)..]
            .iter()
            .map(|line| (*line).to_owned())
            .collect();
        Err(Refused { code, said })
    }

    /// Whether the path is a folder.
    pub(crate) fn is_dir(&self, path: &str) -> bool {
        self.root.join(path).is_dir()
    }

    /// The names of the folders in a folder, sorted; empty without the folder, an error when it cannot be read.
    pub(crate) fn folders_in(&self, path: &str) -> Result<Vec<String>, String> {
        let entries = match std::fs::read_dir(self.root.join(path)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let kind = std::fs::metadata(entry.path()).map_err(|error| error.to_string())?;
            if kind.is_dir() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort_unstable();
        Ok(names)
    }

    /// The text of a file, every newline `\n`; `None` without the file, `Some(Err)` when it is there but cannot be
    /// read as UTF-8 text.
    pub(crate) fn read_strict(&self, path: &str) -> Option<Result<String, String>> {
        let path = self.root.join(path);
        // Only "not found" is absent: a permission error, say, says nothing about the file.
        match std::fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => Some(Err(error.to_string())),
            Ok(_) => Some(
                std::fs::read_to_string(path)
                    .map(|read| read.replace("\r\n", "\n").replace('\r', "\n"))
                    .map_err(|error| error.to_string()),
            ),
        }
    }
}
