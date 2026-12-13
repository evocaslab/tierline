//! The docs page (`docs/site/`) shows recorded runs of this binary. This test runs them again and compares, so the
//! page cannot say what `check` does not. `TIERLINE_WRITE_DOCS=1` rewrites `docs/site/data.js`.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a run that cannot be recorded fails the test"
)]

mod common;

use std::path::Path;

use common::{Fixture, lines};
use serde_json::{Value, json};

/// The kinds, and whether `init` writes them. A deployed kind starts from the `tool` setup with the kind changed.
const KINDS: [(&str, bool); 8] = [
    ("tool", true),
    ("library", true),
    ("desktop-app", true),
    ("notes", true),
    ("web-app", false),
    ("bot", false),
    ("client-app", false),
    ("static-site", false),
];

/// (id, what the page calls it, the one edit).
type Break = (&'static str, &'static str, fn(&Fixture));

const BREAKS: [Break; 6] = [
    ("nothing", "Nothing: the setup as written", |_| {}),
    ("no-hook", "Remove the commit hooks", |repo| {
        repo.write(".pre-commit-config.yaml", "repos: []\n");
    }),
    ("warn", "Let the hook only warn (--warn)", |repo| {
        repo.replace(
            ".pre-commit-config.yaml",
            "tierline check",
            "tierline check --warn",
        );
    }),
    (
        "tier",
        "Make T2 name a recipe that does not exist",
        |repo| {
            repo.replace("AGENTS.md", "just q-check", "just q-full");
        },
    ),
    ("release", "Delete the release recipe", |repo| {
        let text = repo.read("justfile");
        let kept = text.split("# Tag a version").next().unwrap();
        repo.write("justfile", kept);
    }),
    ("model", "Delete the dev-flow model", |repo| {
        std::fs::remove_file(repo.root().join("docs/architecture/dev-flow/atlas.yaml")).unwrap();
    }),
];

/// A committed new setup of one kind.
fn setup(kind: &str, written_by_init: bool) -> Fixture {
    let repo = Fixture::empty();
    let start = if written_by_init { kind } else { "tool" };
    assert!(repo.run(&["init", "--kind", start]).status.success());
    if !written_by_init {
        repo.replace("dev-flow.toml", "\"tool\"", &format!("\"{kind}\""));
        repo.replace("AGENTS.md", "dev-flow: tool", &format!("dev-flow: {kind}"));
    }
    repo.commit("setup", "2030-01-01T00:00:00Z");
    repo
}

/// What a person sees from `tierline check`, and the findings behind it. No atlas binary, as on most machines.
fn run(repo: &Fixture) -> Value {
    let check = |args: &[&str]| {
        repo.command(args)
            .env("TIERLINE_ATLAS_BIN", "")
            .output()
            .unwrap()
    };
    let plain = check(&["check"]);
    let findings: Vec<Value> = lines(&check(&["check", "--json"]).stdout)
        .iter()
        .map(|line| {
            let mut finding: Value = serde_json::from_str(line).unwrap();
            finding.as_object_mut().unwrap().remove("schema_version");
            finding
        })
        .collect();
    let mut said = lines(&plain.stdout);
    said.extend(lines(&plain.stderr));
    json!({"exit": plain.status.code(), "lines": said, "findings": findings})
}

fn budgets(repo: &Fixture) -> Value {
    ["commit", "landing", "release", "nightly"]
        .iter()
        .map(|tier| {
            let done = repo.run(&["budget", tier]);
            let seconds: f64 = lines(&done.stdout)[0].parse().unwrap();
            ((*tier).to_owned(), json!(seconds))
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

fn recorded() -> String {
    let kinds: Vec<Value> = KINDS
        .iter()
        .map(|&(kind, written_by_init)| {
            let runs: Vec<Value> = BREAKS
                .iter()
                .map(|(id, _, edit)| {
                    let repo = setup(kind, written_by_init);
                    if kind != "notes" || *id != "release" {
                        edit(&repo);
                    }
                    let mut entry = run(&repo);
                    entry["id"] = json!(id);
                    entry
                })
                .collect();
            json!({"kind": kind, "init": written_by_init, "runs": runs})
        })
        .collect();
    let breaks: Vec<Value> = BREAKS
        .iter()
        .map(|(id, label, _)| json!({"id": id, "label": label}))
        .collect();
    let data = json!({
        "budgets": budgets(&setup("tool", true)),
        "breaks": breaks,
        "kinds": kinds,
    });
    // The version changes at each release and is not what the page shows.
    let text = serde_json::to_string_pretty(&data)
        .unwrap()
        .replace(env!("CARGO_PKG_VERSION"), "X.Y.Z");
    format!(
        "// Recorded runs of `tierline check`, written by crates/tierline/tests/docs_site.rs. Do not edit.\n\
         export default {text};\n"
    )
}

#[test]
fn the_docs_page_shows_what_check_really_says() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/site/data.js");
    let now = recorded();
    if std::env::var_os("TIERLINE_WRITE_DOCS").is_some() {
        std::fs::write(&path, &now).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == now,
        "docs/site/data.js is out of date: run `TIERLINE_WRITE_DOCS=1 cargo test -p evocaslab-tierline --test docs_site`"
    );
}
