//! The checkout on disk: files, `git`, `just` and the atlas binary. Only `git` reaches the network, and only for
//! `landed` and `branches`.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use tierline_core::check::{Checkout, MODEL_DIR};
use tierline_core::flow;

use crate::tree::{output_within, seconds_from_env};

const JUSTFILES: [&str; 3] = ["justfile", "Justfile", ".justfile"];

/// A repo folder.
#[derive(Debug)]
pub(crate) struct Disk {
    pub root: PathBuf,
}

/// Seconds a `git`, `just` or atlas call may take; `TIERLINE_TOOL_TIMEOUT` sets another.
const TOOL_TIMEOUT: f64 = 600.0;
/// The code of a call over that time.
const TIMED_OUT: i32 = 124;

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

/// A file's bytes as text, invalid UTF-8 replaced and every newline `\n`.
fn text(bytes: &[u8]) -> String {
    newlines(&String::from_utf8_lossy(bytes))
}

fn newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The limit of one tool call.
pub(crate) fn tool_timeout() -> Duration {
    seconds_from_env("TIERLINE_TOOL_TIMEOUT", TOOL_TIMEOUT)
}

/// Run a program in `cwd` without the caller's `GIT_*` variables, identity ones aside; (127, "") when it cannot run, (124, "") over
/// the time limit.
pub(crate) fn run(program: &Path, args: &[OsString], cwd: &Path) -> (i32, String) {
    run_on(program, args, cwd, None)
}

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

/// A `git` call that did not succeed.
#[derive(Debug)]
pub(crate) struct Refused {
    pub code: i32,
    /// The last lines `git` wrote to its error output.
    pub said: Vec<String>,
}

/// A command in `cwd` without the caller's `GIT_*` variables, identity ones aside.
fn command(program: &Path, args: &[OsString], cwd: &Path) -> Command {
    // omma:ignore rust-command-dynamic the program is git, just or the atlas binary the user names, with no shell
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).stdin(Stdio::null());
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        // Who writes a note is the caller's to say.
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

/// [`run`], with `GIT_INDEX_FILE` set to `index`.
fn run_on(program: &Path, args: &[OsString], cwd: &Path, index: Option<&Path>) -> (i32, String) {
    let mut command = command(program, args, cwd);
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    let (code, out, _) = finish(&mut command);
    (code, out)
}

impl Disk {
    /// A `git` call that changes something or asks a remote: it says why it failed, signs in as the caller does, and
    /// never waits at a prompt of `git`. `git` runs no maintenance after it.
    pub(crate) fn git_action(&self, args: &[&str]) -> Result<String, Refused> {
        let args = [&NO_MAINTENANCE[..], args].concat();
        let mut command = command(Path::new("git"), &git_args(&args), &self.root);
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

    /// [`Checkout::git`] on another index file, so that the caller's index is left alone.
    pub(crate) fn git_on(&self, index: &Path, args: &[&str]) -> (i32, String) {
        run_on(Path::new("git"), &git_args(args), &self.root, Some(index))
    }

    /// The index a hook of `git commit -a` or `git commit <path>` gets in `GIT_INDEX_FILE`. It is read only when it
    /// lies in this repository's git folder: the one of another repository says nothing here.
    fn hook_index(&self) -> Option<PathBuf> {
        std::env::var_os("GIT_INDEX_FILE")
            .map(|named| self.root.join(named))
            .filter(|index| {
                let (code, dir) = self.git(&["rev-parse", "--absolute-git-dir"]);
                let folder = index.parent().and_then(|p| p.canonicalize().ok());
                code == 0
                    && Path::new(dir.trim_end())
                        .canonicalize()
                        .is_ok_and(|dir| folder.is_some_and(|f| f.starts_with(dir)))
            })
    }

    /// The files under `path` the index changes against HEAD.
    fn staged_names(&self, path: &str) -> Vec<String> {
        let args = git_args(&[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "--",
            path,
        ]);
        let index = self.hook_index();
        let (code, out) = run_on(Path::new("git"), &args, &self.root, index.as_deref());
        if code != 0 {
            return Vec::new();
        }
        out.lines().map(str::to_owned).collect()
    }
}

/// `TIERLINE_ATLAS_BIN` (empty: none), else `evocaslab-atlas` on `PATH` (`atlas` is an unrelated database tool).
fn atlas_binary() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("TIERLINE_ATLAS_BIN") {
        return (!named.is_empty()).then(|| PathBuf::from(named));
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join("evocaslab-atlas"))
        .find(|path| path.is_file())
}

impl Checkout for Disk {
    fn read(&self, path: &str) -> Option<String> {
        // omma:ignore rust-fs-dynamic-path read-only, of files the repository under check names, as the user
        std::fs::read(self.root.join(path))
            .ok()
            .map(|bytes| text(&bytes))
    }

    fn read_strict(&self, path: &str) -> Option<Result<String, String>> {
        read_strict(&self.root.join(path))
    }

    fn is_file(&self, path: &str) -> bool {
        self.root.join(path).is_file()
    }

    fn is_dir(&self, path: &str) -> bool {
        self.root.join(path).is_dir()
    }

    fn files_in(&self, path: &str) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.root.join(path)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        names.sort_unstable();
        names
    }

    fn folders_in(&self, path: &str) -> Result<Vec<String>, String> {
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

    fn script(&self, word: &str) -> Option<String> {
        let script = self.root.join(word).canonicalize().ok()?;
        let root = self.root.canonicalize().ok()?;
        (script.starts_with(root) && script.is_file())
            .then(|| std::fs::read(script).ok())
            .flatten()
            .map(|bytes| text(&bytes))
    }

    fn git(&self, args: &[&str]) -> (i32, String) {
        run(Path::new("git"), &git_args(args), &self.root)
    }

    fn staged(&self, path: &str) -> bool {
        !self.staged_names(path).is_empty()
    }

    fn staged_changes(&self, path: &str) -> Vec<(String, Option<String>, Option<String>)> {
        let index = self.hook_index();
        let show = |spec: String, on: Option<&Path>| -> Option<String> {
            let (code, out) = run_on(
                Path::new("git"),
                &git_args(&["show", &spec]),
                &self.root,
                on,
            );
            (code == 0).then_some(out)
        };
        self.staged_names(path)
            .into_iter()
            .map(|name| {
                let old = show(format!("HEAD:{name}"), None);
                let new = show(format!(":{name}"), index.as_deref());
                (name, old, new)
            })
            .collect()
    }

    fn just_dump(&self) -> Option<serde_json::Value> {
        // Never let `just` search the parent folders: only the repo's own justfile counts.
        let Some(justfile) = JUSTFILES
            .iter()
            .map(|name| self.root.join(name))
            .find(|path| path.is_file())
        else {
            return Some(serde_json::json!({}));
        };
        let args: [OsString; 7] = [
            "--justfile".into(),
            justfile.into(),
            "--working-directory".into(),
            self.root.clone().into(),
            "--dump".into(),
            "--dump-format".into(),
            "json".into(),
        ];
        let (code, out) = run(Path::new("just"), &args, &self.root);
        if code != 0 {
            return None;
        }
        serde_json::from_str::<serde_json::Value>(&out)
            .ok()
            .filter(|dump| dump.as_object().is_some_and(|map| !map.is_empty()))
    }

    fn atlas_check(&self) -> Option<i32> {
        let binary = atlas_binary()?;
        let args: [OsString; 2] = ["check".into(), self.root.join(MODEL_DIR).into()];
        Some(run(&binary, &args, &self.root).0)
    }
}

pub(crate) fn read_strict(path: &Path) -> Option<Result<String, String>> {
    // Only "not found" is absent: a permission error, say, says nothing about the file.
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => Some(Err(error.to_string())),
        Ok(_) => Some(
            std::fs::read_to_string(path)
                .map(|read| newlines(&read))
                .map_err(|error| error.to_string()),
        ),
    }
}

/// The repo's `dev-flow.toml`, `None` without one.
///
/// # Errors
///
/// When the file is there and refused.
pub(crate) fn flow_file(dir: &Path) -> Result<Option<flow::FlowFile>, flow::FlowError> {
    read_strict(&dir.join(flow::FILE))
        .map(|read| {
            read.map_err(flow::FlowError::Unreadable)
                .and_then(|text| flow::parse(&text))
        })
        .transpose()
}
