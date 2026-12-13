//! `init`: write the smallest setup that passes `check` into a repository that has none of it.

use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use clap::builder::PossibleValuesParser;

use crate::checkout;
use crate::commands::Failure;
use crate::output;

/// The kinds that need no smoke recipe and no `deploy-*` tag, which a new setup cannot have.
const KINDS: [&str; 4] = ["tool", "library", "desktop-app", "notes"];

/// (path in the repository, content). `@KIND@` and `@VERSION@` are filled in.
const FILES: [(&str, &str); 11] = [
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

pub(crate) fn init(args: &InitArgs) -> Result<ExitCode, Failure> {
    let dir = &args.dir;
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
    if code != 0 || !prefix.trim().is_empty() {
        return Err(not_root());
    }
    let mut there = Vec::new();
    for path in FILES.iter().map(|(path, _)| *path).chain(ALSO) {
        if taken(&dir.join(path))? {
            there.push(path);
        }
    }
    if !there.is_empty() {
        return Err(refused(format!(
            "init writes into a repository without these files and changes none; already there: {}",
            there.join(", ")
        )));
    }
    for (path, template) in FILES {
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
