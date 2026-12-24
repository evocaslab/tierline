//! A fixture repo that passes every rule, built from scratch; each test breaks one thing.

#![allow(dead_code, reason = "each test file uses its own part of the fixture")]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const AGENTS: &str = "\
# app

dev-flow: web-app

Flow: [dev-flow](docs/dev-flow.md). User-visible changes get a `changes/` fragment.

- T0 commit: `just repos-commit`. T1 push: `just q-gate-bg`. T2 landing: `just q-check`.
- T3 after merge: `just smoke`. T4 nightly: `nightly.yml`.
";

pub const FLOW: &str = "kind = \"web-app\"\ntool = \"0.1.0\"\n";

pub const JUSTFILE: &str = "\
q-check:
    prek run --all-files

release version:
    prek run --all-files
    git tag -a deploy-{{ version }} -m x

smoke:
    curl -f http://localhost/health

e2e:
    npx playwright test

repos-commit:
    git commit

q-gate-bg:
    just q-check
";

pub const CONFIG: &str = "\
repos:
  - repo: local
    hooks:
      - id: lint
        name: lint
        entry: 'true'
        language: system
      - id: e2e-changed
        name: e2e on the changed pages
        entry: npx playwright test
        language: system
        files: ^web/
      - id: dev-flow
        name: dev-flow
        language: python
        entry: tierline check
        additional_dependencies: [\"evocaslab-tierline==0.1.0\"]
        pass_filenames: false
";

pub const CI: &str = "\
name: ci
on: [pull_request]
jobs:
  check:
    name: dev-flow
    runs-on: ubuntu-latest
    steps:
      - run: prek run dev-flow --all-files
";

pub const NIGHTLY: &str = "\
name: nightly
on:
  schedule:
    - cron: '0 2 * * *'
jobs:
  full:
    runs-on: ubuntu-latest
    steps: []
";

pub const CONFIG_PATH: &str = ".pre-commit-config.yaml";
pub const CI_PATH: &str = ".github/workflows/ci.yml";
pub const MODEL_PATH: &str = "docs/architecture/dev-flow/atlas.yaml";
const DATE: &str = "2030-01-01T00:00:00Z";

/// A temporary repo with its tools.
pub struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    /// The repo that passes every rule.
    pub fn good() -> Self {
        let fixture = Self::empty();
        fixture.write("AGENTS.md", AGENTS);
        fixture.write("dev-flow.toml", FLOW);
        fixture.write("justfile", JUSTFILE);
        fixture.write(CONFIG_PATH, CONFIG);
        fixture.write(CI_PATH, CI);
        fixture.write(".github/workflows/nightly.yml", NIGHTLY);
        fixture.write(MODEL_PATH, "atlas: 0\n");
        fixture.commit("base", DATE);
        fixture.git(&["tag", "deploy-1"]);
        fixture
    }

    /// An empty git repo.
    pub fn empty() -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(fixture.root()).unwrap();
        fixture.git(&["init", "-q", "-b", "main"]);
        fixture.atlas(0);
        fixture
    }

    pub fn root(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn atlas_path(&self) -> PathBuf {
        self.dir.path().join("atlas")
    }

    /// A fake atlas binary that exits with `code`.
    pub fn atlas(&self, code: i32) {
        let path = self.atlas_path();
        std::fs::write(&path, format!("#!/bin/sh\nexit {code}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A `PATH` on which each of `names` only sleeps, in a child of its own.
    pub fn stuck(&self, names: &[&str]) -> OsString {
        let dir = self.root().join(".git/stuck");
        std::fs::create_dir_all(&dir).unwrap();
        for name in names {
            let path = dir.join(name);
            std::fs::write(&path, "#!/bin/sh\nsleep 30\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let old = std::env::var_os("PATH").unwrap();
        std::env::join_paths(std::iter::once(dir).chain(std::env::split_paths(&old))).unwrap()
    }

    pub fn write(&self, path: &str, content: &str) {
        let full = self.root().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, content).unwrap();
    }

    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root().join(path)).unwrap()
    }

    /// Replace `from`, which must be there, in a file.
    pub fn replace(&self, path: &str, from: &str, to: &str) {
        let text = self.read(path);
        assert!(text.contains(from), "{path} has no {from:?}");
        self.write(path, &text.replace(from, to));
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

    /// A `git` call on another index file.
    pub fn git_index(&self, index: &Path, args: &[&str]) {
        let done = isolated(Command::new("git"), &self.root())
            .args(args)
            .env("GIT_INDEX_FILE", index)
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
        let mut command = isolated(Command::new(env!("CARGO_BIN_EXE_tierline")), &self.root());
        command
            .args(args)
            .env("TIERLINE_ATLAS_BIN", self.atlas_path())
            .env_remove("GITHUB_ACTIONS");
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

    /// The failure lines of `check` with a base and the required check, and its exit code.
    pub fn check(&self) -> (Vec<String>, i32) {
        let done = self.run(&["check", "--base", "HEAD", "--required", "dev-flow"]);
        (lines(&done.stdout), done.status.code().unwrap())
    }

    /// `check` must fail with a line that contains `expected`.
    #[track_caller]
    pub fn fails_with(&self, expected: &str) {
        let (found, code) = self.check();
        assert!(
            found.iter().any(|line| line.contains(expected)),
            "no line with {expected:?} in {found:#?}"
        );
        assert_eq!(code, 1);
    }

    /// `check` must pass.
    #[track_caller]
    pub fn passes(&self) {
        assert_eq!(self.check(), (Vec::new(), 0));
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
