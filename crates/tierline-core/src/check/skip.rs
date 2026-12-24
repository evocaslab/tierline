//! Skips: each needs a reason, is shown where it applies, and is a finding when it skips nothing.

use serde::Serialize;

use super::{Finding, Options, State};

const NO_REASON: &str = "skip-no-reason";
const UNUSED: &str = "skip-unused";

/// One skip of a rule, from `--skip` or `[check] skip`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Skip {
    /// The short name of the rule.
    pub rule: String,
    /// Why; `""`: the skip does not apply.
    pub reason: String,
    /// The day (`YYYY-MM-DD`) it was added, when the file says.
    pub added: Option<String>,
}

/// A skip that applies, in the shape of the `suppression` of a `check-result/1` record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suppression {
    /// `--skip` or `dev-flow.toml [check] skip`.
    pub who: &'static str,
    /// The reason given.
    pub why: String,
    /// The day it was added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    /// `file:dev-flow.toml` for a skip in the file.
    #[serde(rename = "where", skip_serializing_if = "Option::is_none")]
    pub place: Option<&'static str>,
}

/// A skip with where it comes from.
#[derive(Debug, Clone, Copy)]
struct Given<'a> {
    skip: &'a Skip,
    file: bool,
}

impl Given<'_> {
    fn has_reason(&self) -> bool {
        !self.skip.reason.trim().is_empty()
    }

    fn who(&self) -> &'static str {
        if self.file {
            "dev-flow.toml [check] skip"
        } else {
            "--skip"
        }
    }
}

fn apply(given: &[Given<'_>], findings: &mut [Finding]) {
    for finding in findings {
        finding.suppression = given
            .iter()
            .find(|g| g.has_reason() && g.skip.rule == finding.rule)
            .map(|g| Suppression {
                who: g.who(),
                why: crate::text::printable(g.skip.reason.trim()),
                added: g.skip.added.clone(),
                place: g.file.then_some("file:dev-flow.toml"),
            });
    }
}

/// The part of a rule that this run had no input for; its answer, though `ok`, does not cover it.
fn part_not_run(rule: &str, options: &Options) -> Option<&'static str> {
    match rule {
        "changelog" if options.base.is_empty() => Some("the entry of a change (no --base)"),
        "ci" if options.required.is_none() => Some("the required checks (not given)"),
        _ => None,
    }
}

/// The parts of rules that did not run although the rule answered `ok`, as (rule, what).
#[must_use]
pub fn parts_not_run(findings: &[Finding], options: &Options) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = findings
        .iter()
        .filter(|f| f.state == State::Ok && f.suppression.is_none())
        .filter_map(|f| part_not_run(f.rule, options).map(|what| (f.rule, what)))
        .collect();
    out.dedup();
    out
}

/// Whether the rule ran in full and found nothing, so that a skip of it skipped nothing.
fn passed(rule: &str, findings: &[Finding], options: &Options) -> bool {
    let mut own = findings.iter().filter(|f| f.rule == rule).peekable();
    own.peek().is_some()
        && own.all(|f| f.state == State::Ok)
        && part_not_run(rule, options).is_none()
}

/// Add the findings about the skips themselves and mark what each skip applies to.
pub(super) fn judge(findings: &mut Vec<Finding>, options: &Options, in_file: &[Skip]) {
    let given: Vec<Given<'_>> = options
        .skip
        .iter()
        .map(|skip| Given { skip, file: false })
        .chain(in_file.iter().map(|skip| Given { skip, file: true }))
        .collect();

    let mut no_reason: Vec<Finding> = given
        .iter()
        .filter(|g| !g.has_reason())
        .map(|g| {
            let rule = &g.skip.rule;
            let how = if g.file {
                format!("{{ rule = \"{rule}\", reason = \"...\" }}")
            } else {
                format!("--skip {rule}=REASON")
            };
            Finding::fail(
                NO_REASON,
                format!(
                    "{} of `{rule}` gives no reason, so it does not apply ({how})",
                    g.who()
                ),
            )
        })
        .collect();
    if no_reason.is_empty() {
        no_reason.push(Finding::ok(NO_REASON, ""));
    }
    findings.append(&mut no_reason);
    apply(&given, findings);

    // A skip of this rule itself is never called unused: there would be no end to it.
    let mut unused: Vec<Finding> = given
        .iter()
        .filter(|g| g.has_reason() && g.skip.rule != UNUSED)
        .filter(|g| passed(&g.skip.rule, findings, options))
        .map(|g| {
            Finding::fail(
                UNUSED,
                format!(
                    "{} of `{}` skips nothing: the rule passes; remove it",
                    g.who(),
                    g.skip.rule
                ),
            )
        })
        .collect();
    if unused.is_empty() {
        unused.push(Finding::ok(UNUSED, ""));
    }
    apply(&given, &mut unused);
    findings.append(&mut unused);
}

/// Whether the finding is about a skip, not about the repository.
#[must_use]
pub fn about_skips(finding: &Finding) -> bool {
    finding.rule == NO_REASON || finding.rule == UNUSED
}
