//! The checkout on disk: files, `git`, `just` and the atlas binary. Nothing here reaches the network.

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

/// Run a program in `cwd` without the caller's `GIT_*` variables; (127, "") when it cannot run, (124, "") over
/// the time limit.
pub(crate) fn run(program: &Path, args: &[OsString], cwd: &Path) -> (i32, String) {
    // omma:ignore rust-command-dynamic the program is git, just or the atlas binary the user names, with no shell
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).stdin(Stdio::null());
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    match output_within(&mut command, tool_timeout()) {
        Ok(done) => (
            done.status.code().unwrap_or(127),
            String::from_utf8_lossy(&done.stdout).into_owned(),
        ),
        Err(error) if error.kind() == ErrorKind::TimedOut => (TIMED_OUT, String::new()),
        Err(_) => (127, String::new()),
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

    fn script(&self, word: &str) -> Option<String> {
        let script = self.root.join(word).canonicalize().ok()?;
        let root = self.root.canonicalize().ok()?;
        (script.starts_with(root) && script.is_file())
            .then(|| std::fs::read(script).ok())
            .flatten()
            .map(|bytes| text(&bytes))
    }

    fn git(&self, args: &[&str]) -> (i32, String) {
        // The repository under check brings its own config: it must not name a program for git to start.
        // `log.showSignature` would start the `gpg.program` of that config for every signed commit.
        let args: Vec<OsString> = [
            "-c",
            "core.fsmonitor=false",
            "-c",
            "log.showSignature=false",
        ]
        .iter()
        .chain(args)
        .map(OsString::from)
        .collect();
        run(Path::new("git"), &args, &self.root)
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

fn read_strict(path: &Path) -> Option<Result<String, String>> {
    if !path.is_symlink() && !path.exists() {
        return None;
    }
    Some(
        std::fs::read_to_string(path)
            .map(|read| newlines(&read))
            .map_err(|error| error.to_string()),
    )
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
