//! The catalogue: one entry per rule of `check`. `rules`, `explain` and the records read it from here, and a test
//! runs every `bad` and `good` example.

/// The prefix of a rule id; `--skip` and the printed lines also take the name without it.
const PREFIX: &str = "dev-flow-";
/// Every rule weighs the same, and enough that one fail rejects under `strict@1` (a fail of weight 40 or more).
const WEIGHT: u8 = 50;

/// What a rule rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// A published source: a link.
    Sourced(&'static str),
    /// A measurement: what was measured.
    Measured(&'static str),
    /// A choice of the authors.
    Judgment,
}

impl Basis {
    /// The printed form.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Sourced(link) => format!("sourced: {link}"),
            Self::Measured(what) => format!("measured: {what}"),
            Self::Judgment => "judgment".to_owned(),
        }
    }
}

/// A repository small enough to read: its files, committed to an empty git repository, and the `check` arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Example {
    /// (path, text)
    pub files: &'static [(&'static str, &'static str)],
    /// The arguments of `check`.
    pub args: &'static [&'static str],
}

/// The catalogue entry of one rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    /// Stable, never reused; the `check` of the rule's record.
    pub id: &'static str,
    /// A few words.
    pub name: &'static str,
    /// What it finds.
    pub what: &'static str,
    /// Why that matters.
    pub why: &'static str,
    /// An example that raises the rule.
    pub bad: Example,
    /// An example that does not.
    pub good: Example,
    /// What to do about a finding.
    pub fix: &'static str,
    /// 0 to 100, the record's `weight`.
    pub weight: u8,
    /// What the rule rests on.
    pub basis: Basis,
    /// The version that added it.
    pub since: &'static str,
    /// The keys a config may set for it, besides `[check] skip`, which takes every rule.
    pub options: &'static [&'static str],
}

impl Rule {
    /// The id without its `dev-flow-` prefix, as `--skip`, `[check] skip` and the printed lines name it.
    #[must_use]
    pub fn short(&self) -> &'static str {
        self.id.strip_prefix(PREFIX).unwrap_or(self.id)
    }
}

/// The entry of a rule, by its id or its short name.
#[must_use]
pub fn find(id: &str) -> Option<&'static Rule> {
    CATALOGUE
        .iter()
        .find(|rule| rule.id == id || rule.short() == id)
}

const fn example(files: &'static [(&'static str, &'static str)]) -> Example {
    Example { files, args: &[] }
}

const LIBRARY: &str = "# app\n\ndev-flow: library\n";
const TIER_LINES: &str = "\
- T0 commit: `just q-fast`. T1 push: none. T2 landing: `just q-check`.
- T3 after merge: none. T4 nightly: none.
";
const HOOKS: &str = "\
repos:
  - repo: local
    hooks:
      - id: lint
        name: lint
        entry: 'true'
        language: system
";
const WIRED: &str = "\
repos:
  - repo: local
    hooks:
      - id: dev-flow
        name: dev-flow
        language: python
        entry: tierline check
        additional_dependencies: [\"evocaslab-tierline==0.7.0\"]
        pass_filenames: false
";
const WORKFLOW: &str = "\
name: ci
on: [pull_request]
jobs:
  check:
    name: dev-flow
    runs-on: ubuntu-latest
    steps:
      - run: prek run dev-flow --all-files
";
const OTHER_JOB: &str = "\
name: ci
on: [pull_request]
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - run: just q-check
";
const MODEL: &str = "docs/architecture/dev-flow/atlas.yaml";
const SKIPPED: &str = "kind = \"tool\"\n[check]\nskip = [{ rule = \"diagram\", reason = \"the model is being drawn\" }]\n";
const PINNED: &str = "kind = \"tool\"\ntool = \"0.7.0\"\n";

/// Every rule, in the order `check` prints them.
pub const CATALOGUE: [Rule; 11] = [
    Rule {
        id: "dev-flow-agents",
        name: "repo kind named",
        what: "`AGENTS.md` or `dev-flow.toml` does not name the repo kind, or `AGENTS.md` does not link the flow",
        why: "the other rules depend on the kind, and an agent reads `AGENTS.md` first",
        bad: example(&[(
            "AGENTS.md",
            "# app\n\nFlow: [dev-flow](docs/dev-flow.md).\n",
        )]),
        good: example(&[(
            "AGENTS.md",
            "# app\n\ndev-flow: library\n\nFlow: [dev-flow](docs/dev-flow.md).\n",
        )]),
        fix: "add the line `dev-flow: <kind>` and a link to a dev-flow.md page to AGENTS.md",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["kind"],
    },
    Rule {
        id: "dev-flow-tiers",
        name: "tiers exist",
        what: "a tier names no recipe, hook or workflow that exists, a gate recipe does nothing, an e2e run (`e2e`, \
               `playwright test`, a `playwright-hook.sh`-style script) is in the landing tier without selecting its \
               files, or an enforced zone has no periodic run behind it",
        why: "a tier that names nothing gates nothing",
        bad: example(&[
            ("AGENTS.md", TIER_LINES),
            ("justfile", "q-fast:\n    prek run\n"),
            (".pre-commit-config.yaml", HOOKS),
        ]),
        good: example(&[
            ("AGENTS.md", TIER_LINES),
            (
                "justfile",
                "q-fast:\n    prek run\n\nq-check:\n    prek run --all-files\n",
            ),
            (".pre-commit-config.yaml", HOOKS),
        ]),
        fix: "name an existing recipe, hook or workflow on each T0 to T4 line of AGENTS.md, or add it",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["[select] zones", "[select] zone-file", "[periodic.<name>]"],
    },
    Rule {
        id: "dev-flow-release",
        name: "release recipe",
        what: "a shipping repo has no recipe that tags a version, or one that tags with no check before it; a \
               deployed one has no release or smoke recipe or no `deploy-*` tag",
        why: "a release by hand can ship a tree that no check saw",
        bad: example(&[
            ("AGENTS.md", LIBRARY),
            ("justfile", "q-check:\n    prek run --all-files\n"),
        ]),
        good: example(&[
            ("AGENTS.md", LIBRARY),
            (
                "justfile",
                "q-check:\n    prek run --all-files\n\nrelease version:\n    just q-check\n    git tag v{{ version }}\n",
            ),
        ]),
        fix: "add `just release` that runs the gate and then tags vX.Y.Z (and `just smoke` when deployed)",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["kind"],
    },
    Rule {
        id: "dev-flow-changelog",
        name: "changelog rule",
        what: "`AGENTS.md` has no changelog rule, or with `--base` a user-visible change has no entry",
        why: "users of a release learn what changed only from what was written when it changed",
        bad: example(&[("AGENTS.md", LIBRARY)]),
        good: example(&[(
            "AGENTS.md",
            "# app\n\ndev-flow: library\n\nA user-visible change adds a line to the changelog.\n",
        )]),
        fix: "write the rule in AGENTS.md; for a change add a changes/ fragment or a `changelog:` line",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["kind"],
    },
    Rule {
        id: "dev-flow-diagram",
        name: "flow model current",
        what: "the Atlas model of the flow is missing, is not current (by commit dates, commits that only move pins \
               or leave the workflow structure alone aside, or by the hook of `[diagram] current-by`) or fails \
               `atlas check` (unknown without the binary)",
        why: "a picture of a flow that changed misleads its reader",
        bad: example(&[("AGENTS.md", LIBRARY)]),
        good: example(&[("AGENTS.md", LIBRARY), (MODEL, "atlas: 0\n")]),
        fix: "add or update docs/architecture/dev-flow/ with the change of the hooks or workflows",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["[diagram] current-by"],
    },
    Rule {
        id: "dev-flow-ci",
        name: "required checks run",
        what: "the workflows folder of a shipping repo is empty, or a required check is no job of a landing-tier \
               workflow",
        why: "a required check that nothing reports blocks every merge, or protects nothing",
        bad: Example {
            files: &[(".github/workflows/ci.yml", OTHER_JOB)],
            args: &["--required", "dev-flow"],
        },
        good: Example {
            files: &[(".github/workflows/ci.yml", WORKFLOW)],
            args: &["--required", "dev-flow"],
        },
        fix: "name a job of a pull_request, merge_group or push workflow like the required check",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["kind"],
    },
    Rule {
        id: "dev-flow-no-vendored",
        name: "no copied script",
        what: "a copy of a script that this tool or another released tool replaces (the check scripts, \
               `setup-just.sh`), or a script or config whose header says it is a copy",
        why: "a copy drifts from its source and goes on passing what the source now refuses",
        bad: example(&[("scripts/needs.py", "print('a copy')\n")]),
        good: example(&[("scripts/build.sh", "#!/bin/sh\necho build\n")]),
        fix: "remove the copy and run what the finding names: this tool, or `uv tool install rust-just` for \
              `setup-just.sh`; the repo that holds the original names it in `[check] originals`",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["[check] originals"],
    },
    Rule {
        id: "dev-flow-wiring",
        name: "check is wired",
        what: "no hook that can fail (no `--warn`) runs `tierline check` at the `tool` version of `dev-flow.toml`, \
               or no CI job (no `SKIP`) runs that hook and no CI job or landing recipe calls `tierline run --tier \
               landing`",
        why: "a check that nothing runs finds nothing",
        bad: example(&[("dev-flow.toml", PINNED)]),
        good: example(&[
            ("dev-flow.toml", PINNED),
            (".pre-commit-config.yaml", WIRED),
            (".github/workflows/ci.yml", WORKFLOW),
        ]),
        fix: "pin `tool` in dev-flow.toml, add the hook with the same pin, and run it in a CI job",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.1.0",
        options: &["tool"],
    },
    Rule {
        id: "dev-flow-pins-fresh",
        name: "tool pin current",
        what: "with `--latest X.Y.Z` only: a pin of this tool (`tool`, the hook config, the workflows) is behind \
               it; the finding says `behind: major`, `minor` or `patch`",
        why: "an old pin misses the rules and fixes of later releases",
        bad: Example {
            files: &[("dev-flow.toml", "kind = \"tool\"\ntool = \"0.6.0\"\n")],
            args: &["--latest", "0.7.0"],
        },
        good: Example {
            files: &[("dev-flow.toml", PINNED)],
            args: &["--latest", "0.7.0"],
        },
        fix: "move every pin (dev-flow.toml, the hook config, the workflows) to the latest release",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.7.0",
        options: &["tool"],
    },
    Rule {
        id: "dev-flow-skip-no-reason",
        name: "skip without a reason",
        what: "a `--skip` or `[check] skip` entry gives no reason; it does not apply",
        why: "a skip nobody can explain is never looked at again",
        bad: example(&[(
            "dev-flow.toml",
            "kind = \"tool\"\n[check]\nskip = [\"diagram\"]\n",
        )]),
        good: example(&[("dev-flow.toml", SKIPPED)]),
        fix: "give the reason: `{ rule = \"...\", reason = \"...\" }` in the file, `--skip RULE=REASON` for a run",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.7.0",
        options: &["[check] skip"],
    },
    Rule {
        id: "dev-flow-skip-unused",
        name: "skip that skips nothing",
        what: "a skip with a reason names a rule that ran in full and passed",
        why: "a stale skip would hide the next finding of its rule",
        bad: example(&[("dev-flow.toml", SKIPPED), (MODEL, "atlas: 0\n")]),
        good: example(&[("dev-flow.toml", SKIPPED)]),
        fix: "remove the skip",
        weight: WEIGHT,
        basis: Basis::Judgment,
        since: "0.7.0",
        options: &["[check] skip"],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::RULES;

    #[test]
    fn the_wired_example_passes_no_file_names_to_check() {
        assert!(WIRED.contains("pass_filenames: false"), "{WIRED}");
    }

    #[test]
    fn the_catalogue_has_the_rules_of_check_and_stable_ids() {
        let names: Vec<&str> = CATALOGUE.iter().map(Rule::short).collect();
        assert_eq!(names, RULES);
        for rule in &CATALOGUE {
            assert!(rule.id.starts_with(PREFIX), "{}", rule.id);
            assert!(
                rule.id
                    .bytes()
                    .all(|b| b == b'-' || b.is_ascii_lowercase() || b.is_ascii_digit()),
                "{}",
                rule.id
            );
            assert!(rule.weight <= 100, "{}", rule.id);
            assert_eq!(find(rule.id), Some(rule));
            assert_eq!(find(rule.short()), Some(rule));
        }
        assert_eq!(find("bogus"), None);
    }
}
