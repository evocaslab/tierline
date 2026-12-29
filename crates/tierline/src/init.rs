//! Set up a new repository or adopt its existing hooks.

mod adopt;

pub(crate) use adopt::{AdoptArgs, adopt};

use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::builder::PossibleValuesParser;
use clap::{Args, ValueEnum};

use crate::checkout;
use crate::commands::Failure;
use crate::output;

/// The kinds that need no smoke recipe and no `deploy-*` tag, which a new setup cannot have.
const KINDS: [&str; 4] = ["tool", "library", "desktop-app", "notes"];

/// Scaffolding profile for `tierline init`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Profile {
    // Plain comments on purpose: a doc comment on a value turns the whole `--help` into its long form.
    Standard,
    Evocaslab,
}

/// (path in the repository, content). `@KIND@` and `@VERSION@` are filled in.
const EVOCASLAB_FILES: [(&str, &str); 11] = [
    ("AGENTS.md", include_str!("init/agents.md")),
    ("dev-flow.toml", include_str!("init/dev-flow.toml.in")),
    (
        ".pre-commit-config.yaml",
        include_str!("init/pre-commit.yaml"),
    ),
    ("justfile", include_str!("init/justfile.in")),
    (
        ".github/workflows/dev-flow.yml",
        include_str!("init/workflow.yml"),
    ),
    ("docs/dev-flow.md", include_str!("init/dev-flow.md")),
    (
        "docs/architecture/dev-flow/atlas.yaml",
        include_str!("init/atlas.yaml"),
    ),
    (
        "docs/architecture/dev-flow/elements/t0.yaml",
        include_str!("init/t0.yaml"),
    ),
    (
        "docs/architecture/dev-flow/elements/t2.yaml",
        include_str!("init/t2.yaml"),
    ),
    (
        "docs/architecture/dev-flow/relations/t0--then--t2.yaml",
        include_str!("init/then.yaml"),
    ),
    (
        "docs/architecture/dev-flow/views/dev-flow.yaml",
        include_str!("init/view.yaml"),
    ),
];

/// Minimal house-free setup: no `docs/dev-flow.md` or Atlas diagram scaffolding.
const STANDARD_FILES: [(&str, &str); 5] = [
    ("AGENTS.md", include_str!("init/agents.standard.md")),
    (
        "dev-flow.toml",
        include_str!("init/dev-flow.standard.toml.in"),
    ),
    (
        ".pre-commit-config.yaml",
        include_str!("init/pre-commit.yaml"),
    ),
    ("justfile", include_str!("init/justfile.in")),
    (
        ".github/workflows/dev-flow.yml",
        include_str!("init/workflow.yml"),
    ),
];

const fn files_for(profile: Profile) -> &'static [(&'static str, &'static str)] {
    match profile {
        Profile::Standard => &STANDARD_FILES,
        Profile::Evocaslab => &EVOCASLAB_FILES,
    }
}

/// What to do when `init` stops because of what is already there.
const NOTHING_WRITTEN: &str = "nothing was written; run init in a new, empty git repository and copy what is missing \
                               here from it, then `tierline check` names what is left";

/// Other names of a file above; writing beside one of them would leave two.
const ALSO: [&str; 3] = [".pre-commit-config.yml", "Justfile", ".justfile"];

#[derive(Debug, Args)]
pub(crate) struct InitArgs {
    /// The root of a git repository.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// The repo kind. A deployed kind also needs a smoke recipe and a `deploy-*` tag, so it is set up by hand.
    #[arg(long, default_value = "tool", value_parser = PossibleValuesParser::new(KINDS))]
    kind: String,
    /// `evocaslab`: the full house setup. `standard`: no house documents or model, their rules skipped.
    #[arg(long, value_enum, default_value_t = Profile::Evocaslab)]
    profile: Profile,
}

/// Whether something is at `path`, a dangling link too. An error: it cannot be said, so nothing may be written.
fn taken(path: &Path) -> Result<bool, Failure> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(refused(format!("{}: {error}", path.display()))),
    }
}

fn refused(message: String) -> Failure {
    Failure { message, code: 1 }
}

fn write_new(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::File::create_new(path)?.write_all(content.as_bytes())
}

fn require_root(dir: &Path) -> Result<(), Failure> {
    let not_root = || {
        Failure::usage(format!(
            "{} is not the root of a git repository (run `git init` first)",
            dir.display()
        ))
    };
    if !dir.is_dir() {
        return Err(not_root());
    }
    let (code, prefix) = checkout::run(
        Path::new("git"),
        &["rev-parse".into(), "--show-prefix".into()],
        dir,
    );
    if code != 0 {
        return Err(not_root());
    }
    if !prefix.trim().is_empty() {
        // Not the advice above: `git init` here would nest a second repository.
        return Err(Failure::usage(format!(
            "{} is inside a git repository but is not its root (`git rev-parse --show-toplevel` prints the root)",
            dir.display()
        )));
    }
    Ok(())
}

pub(crate) fn init(args: &InitArgs) -> Result<ExitCode, Failure> {
    let dir = &args.dir;
    require_root(dir)?;
    let files = files_for(args.profile);
    let mut there = Vec::new();
    for path in files.iter().map(|(path, _)| *path).chain(ALSO) {
        // A path that cannot be looked at (`docs` is a file) stops it too, with the same way on.
        if taken(&dir.join(path))
            .map_err(|failure| refused(format!("{}\n{NOTHING_WRITTEN}", failure.message)))?
        {
            there.push(path);
        }
    }
    if !there.is_empty() {
        return Err(refused(format!(
            "init writes into a repository without these files and changes none; already there: {}\n\
             {NOTHING_WRITTEN}",
            there.join(", ")
        )));
    }
    for (path, template) in files {
        let content = template
            .replace("@KIND@", &args.kind)
            .replace("@VERSION@", env!("CARGO_PKG_VERSION"));
        write_new(&dir.join(path), &content)
            .map_err(|error| refused(format!("{path}: {error}")))?;
        output::line(&format!("wrote {path}"));
    }
    output::line("next: prek install && git add -A && git commit; then: tierline check");
    Ok(ExitCode::SUCCESS)
}
