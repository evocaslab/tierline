//! The CLI surface as a golden file: `--help` of the command and of every subcommand, plus the agent page that
//! documents the `tierline.toml` and `dev-flow.toml` keys and the `--json` shapes.
//!
//! Any change to that text fails here until the golden file is updated on purpose (`UPDATE_GOLDEN=1 cargo test -p
//! evocaslab-tierline --test golden`). `scripts/release/bump.sh` then reads the diff against the last tag: a line
//! removed from the golden file is a breaking change and needs a breaking version bump.

#![expect(
    clippy::expect_used,
    reason = "a binary that cannot run or a file that cannot be written fails its test"
)]

use std::path::PathBuf;
use std::process::Command;

fn tierline(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_tierline"))
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .expect("the binary runs");
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    String::from_utf8(out.stdout).expect("utf-8 help text")
}

/// The command names under the `Commands:` heading of a help text.
fn subcommands(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_owned)
        .collect()
}

fn surface() -> String {
    let top = tierline(&["--help"]);
    let mut parts = vec![format!("$ tierline --help\n{top}")];
    for name in subcommands(&top) {
        let help = tierline(&[name.as_str(), "--help"]);
        parts.push(format!("$ tierline {name} --help\n{help}"));
    }
    parts.push(format!(
        "$ tierline agent-help\n{}",
        tierline(&["agent-help"])
    ));
    parts.join("\n")
}

#[test]
fn cli_surface_matches_the_golden_file() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/cli-surface.txt");
    let now = surface();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &now).expect("write the golden file");
        return;
    }
    let golden = std::fs::read_to_string(&path).expect("tests/golden/cli-surface.txt exists");
    assert!(
        golden == now,
        "the CLI surface changed: review the diff, run with UPDATE_GOLDEN=1, and pick the version bump by docs/RELEASING.md"
    );
}

#[test]
fn agent_help_shows_every_init_option() {
    let init_help = tierline(&["init", "--help"]);
    let agent = tierline(&["agent-help"]);
    let init_line = agent
        .lines()
        .find(|line| line.trim_start().starts_with("tierline init "))
        .expect("agent-help lists init");
    let options = init_help
        .lines()
        .skip_while(|line| *line != "Options:")
        .skip(1);
    let mut found = 0;
    for line in options {
        let Some(flag) = line.split_whitespace().next() else {
            continue;
        };
        if flag.starts_with("--") {
            assert!(init_line.contains(flag), "missing {flag} in: {init_line}");
            found += 1;
        }
    }
    assert!(found >= 2, "expected --kind and --profile in init --help");
    assert!(
        init_line.contains("--profile standard|evocaslab"),
        "missing profile values in: {init_line}"
    );
}
