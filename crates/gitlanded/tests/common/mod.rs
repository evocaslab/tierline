//! A temporary git repository that the binary runs in.

#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const DATE: &str = "2030-01-01T00:00:00Z";

pub struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    /// An empty git repo.
    pub fn empty() -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(fixture.root()).unwrap();
        fixture.git(&["init", "-q", "-b", "main"]);
        fixture
    }

    pub fn root(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    pub fn write(&self, path: &str, content: &str) {
        let full = self.root().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, content).unwrap();
    }

    pub fn git(&self, args: &[&str]) {
        self.git_at(args, DATE);
    }

    fn git_at(&self, args: &[&str], date: &str) {
        let done = isolated(Command::new("git"), &self.root())
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(["-c", "tag.gpgsign=false", "-c", "core.hooksPath="])
            .args(args)
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .unwrap();
        assert!(done.status.success(), "git {args:?}: {done:?}");
    }

    /// What a `git` call prints, trimmed.
    pub fn git_out(&self, args: &[&str]) -> String {
        let done = isolated(Command::new("git"), &self.root())
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "git {args:?}: {done:?}");
        String::from_utf8_lossy(&done.stdout).trim().to_owned()
    }

    pub fn commit(&self, message: &str, date: &str) {
        self.git_at(&["add", "-A"], date);
        self.git_at(&["commit", "-q", "--allow-empty", "-m", message], date);
    }

    /// The binary, run in the fixture's environment.
    pub fn command(&self, args: &[&str]) -> Command {
        let program = Command::new(env!("CARGO_BIN_EXE_gitlanded"));
        let mut command = isolated(program, &self.root());
        command.args(args);
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// [`Self::run`] with extra environment variables.
    pub fn run_with(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        self.command(args)
            .envs(envs.iter().copied())
            .output()
            .unwrap()
    }
}

fn isolated(mut command: Command, cwd: &Path) -> Command {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
        .current_dir(cwd)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

pub fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::to_owned)
        .collect()
}
