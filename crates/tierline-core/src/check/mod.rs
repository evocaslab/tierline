//! `check`: every rule of the development flow over one checkout.

mod agents;
pub mod branches;
mod catalogue;
mod changelog;
mod ci;
mod diagram;
pub mod landed;
mod latest;
mod pins;
pub mod proof;
mod release;
mod repo;
mod script;
mod skip;
mod tiers;
mod vendored;
mod wiring;

pub use catalogue::{Basis, CATALOGUE, Example, Rule, find};
pub use latest::version;
use repo::Repo;
use serde::Serialize;
pub use skip::{Skip, Suppression, about_skips, parts_not_run};

use crate::flow;

/// The folder of the Atlas model of the repo's own flow.
pub const MODEL_DIR: &str = "docs/architecture/dev-flow";

/// What the rules read of a checkout. Paths are relative to its root and use `/`.
pub trait Checkout {
    /// The text of a file, invalid UTF-8 replaced; `None` when it is not a readable file.
    fn read(&self, path: &str) -> Option<String>;
    /// `None` without the file, `Some(Err)` when it is there but cannot be read as UTF-8 text.
    fn read_strict(&self, path: &str) -> Option<Result<String, String>>;
    /// Whether the path is a file.
    fn is_file(&self, path: &str) -> bool;
    /// Whether the path is a folder.
    fn is_dir(&self, path: &str) -> bool;
    /// The names of the files in a folder, sorted.
    fn files_in(&self, path: &str) -> Vec<String>;
    /// The names of the folders in a folder, sorted; empty without the folder.
    ///
    /// # Errors
    ///
    /// When the folder is there and cannot be read.
    fn folders_in(&self, path: &str) -> Result<Vec<String>, String>;
    /// The text of a script that a recipe line names, only when it is a file inside the repo.
    fn script(&self, word: &str) -> Option<String>;
    /// Exit code and standard output of `git`; 127 when it cannot run.
    fn git(&self, args: &[&str]) -> (i32, String);
    /// Whether the index holds a change of `path` that is not committed yet; inside a hook, the index of that commit.
    fn staged(&self, _path: &str) -> bool {
        false
    }
    /// Each file under `path` the index changes: its name, its text at HEAD and its text in the index (`None` when it
    /// is absent there).
    fn staged_changes(&self, _path: &str) -> Vec<(String, Option<String>, Option<String>)> {
        Vec::new()
    }
    /// `just --dump` of the repo's own justfile: `{}` without one, `None` when it cannot be parsed.
    fn just_dump(&self) -> Option<serde_json::Value>;
    /// The exit code of `atlas check` on [`MODEL_DIR`]; `None` without an atlas binary.
    fn atlas_check(&self) -> Option<i32>;
}

/// The state of one answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum State {
    /// The rule holds.
    #[serde(rename = "ok")]
    Ok,
    /// The rule is broken.
    #[serde(rename = "fail")]
    Fail,
    /// What the rule needs cannot be read: never a pass, never a failure.
    #[serde(rename = "unknown")]
    Unknown,
    /// The rule does not apply to this repo.
    #[serde(rename = "n.a.")]
    NotApplicable,
}

/// One rule's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// The rule name.
    pub rule: &'static str,
    /// The answer.
    pub state: State,
    /// What is wrong, or what was found.
    pub message: String,
    /// Who skipped the rule; the answer is then shown and does not count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppression: Option<Suppression>,
}

impl Finding {
    fn new(rule: &'static str, state: State, message: impl Into<String>) -> Self {
        Self {
            rule,
            state,
            // Messages quote file names and tags of the repo under check.
            message: crate::text::printable(&message.into()),
            suppression: None,
        }
    }

    fn fail(rule: &'static str, message: impl Into<String>) -> Self {
        Self::new(rule, State::Fail, message)
    }

    fn unknown(rule: &'static str, message: impl Into<String>) -> Self {
        Self::new(rule, State::Unknown, message)
    }

    fn ok(rule: &'static str, message: impl Into<String>) -> Self {
        Self::new(rule, State::Ok, message)
    }

    /// Whether the answer makes the check fail.
    #[must_use]
    pub fn fails(&self) -> bool {
        self.state == State::Fail && self.suppression.is_none()
    }

    /// The printed line.
    #[must_use]
    pub fn line(&self) -> String {
        format!("dev-flow {}: {}", self.rule, self.message)
            .trim_end()
            .to_owned()
    }
}

/// What the caller knows that the checkout does not say.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The repo kind, instead of what the repo says.
    pub kind: String,
    /// A registry's kind mark, used for the release rules when the repo names no kind.
    pub registry_kind: String,
    /// A ref: judge the changelog entry of the changes since it.
    pub base: String,
    /// The required checks of the default branch; `None`: not read.
    pub required: Option<Vec<String>>,
    /// Skips of this run, besides those of `dev-flow.toml`; each names one of [`RULES`].
    pub skip: Vec<Skip>,
    /// The latest released version of this tool, for `pins-fresh`; `""`: the rule does not apply.
    pub latest: String,
}

/// The short names of the rules of `check`, in the order it prints them; [`CATALOGUE`] describes each.
pub const RULES: [&str; 11] = [
    "agents",
    "tiers",
    "release",
    "changelog",
    "diagram",
    "ci",
    "no-vendored",
    "wiring",
    "pins-fresh",
    "skip-no-reason",
    "skip-unused",
];

/// Every rule's findings for a checkout. Those of a rule that `options.skip` or `[check] skip` in `dev-flow.toml`
/// skips with a reason carry a [`Suppression`].
pub fn check(checkout: &dyn Checkout, options: &Options) -> Vec<Finding> {
    let repo = Repo::load(checkout, options);
    let in_file: &[Skip] = match &repo.flow {
        Some(Ok(file)) => &file.check.skip,
        _ => &[],
    };
    let mut findings = run_all(&repo, options);
    skip::judge(&mut findings, options, in_file);
    findings
}

fn run_all(repo: &Repo<'_>, options: &Options) -> Vec<Finding> {
    let mut findings = agents::check(repo);
    findings.extend(tiers::check(repo));
    findings.extend(release::check(repo));
    findings.extend(changelog::check(repo, &options.base));
    findings.extend(diagram::check(repo));
    findings.extend(ci::check(repo, options.required.as_deref()));
    findings.extend(vendored::check(repo));
    findings.extend(wiring::check(repo));
    findings.extend(latest::check(repo, &options.latest));
    findings
}

/// The `context` names of the required status checks in a saved `rules/branches/<branch>` answer of GitHub.
///
/// # Errors
///
/// When the text is not a JSON list.
pub fn required_from_rules(json: &str) -> Result<Vec<String>, String> {
    let rules: Vec<serde_json::Value> = serde_json::from_str(json)
        .map_err(|error| format!("not a list of branch rules: {error}"))?;
    Ok(rules
        .iter()
        .filter(|rule| rule["type"] == "required_status_checks")
        .filter_map(|rule| rule["parameters"]["required_status_checks"].as_array())
        .flatten()
        .filter_map(|row| row["context"].as_str().map(str::to_owned))
        .collect())
}

/// Whether the kind names a repo of [`flow::KINDS`].
fn is_kind(kind: &str) -> bool {
    flow::KINDS.contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_checks_are_read_from_branch_rules() {
        let json = r#"[{"type":"deletion"},{"type":"required_status_checks",
            "parameters":{"required_status_checks":[{"context":"dev-flow"},{"context":"gate"}]}}]"#;
        assert_eq!(required_from_rules(json).unwrap(), ["dev-flow", "gate"]);
        required_from_rules("{}").unwrap_err();
    }

    #[test]
    fn a_line_has_no_trailing_space() {
        assert_eq!(Finding::ok("ci", "").line(), "dev-flow ci:");
    }
}
