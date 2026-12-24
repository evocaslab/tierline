//! `check --format ommascore`: the findings as `OmmaScore` `check-result/1` records, one per rule.
//!
//! tierline does not judge them: the records go to `ommascore verdict` (or any reader of the format) together with
//! the records of other checkers about the same subject. An `unknown` finding stays `unknown`, never a pass.

use std::path::Path;

use serde::Serialize;
use tierline_core::check::{Checkout, Finding, State, Suppression};

/// Every rule weighs the same, and enough that one fail rejects under `strict@1` (a fail of weight 40 or more).
const WEIGHT: u8 = 50;
/// The rules are deterministic, not guesses.
const CONFIDENCE: u8 = 100;
/// The tool in each record.
const CHECKER: &str = concat!("tierline ", env!("CARGO_PKG_VERSION"));

/// One `check-result/1` record.
#[derive(Debug, Serialize)]
pub(crate) struct Record {
    subject: String,
    check: String,
    checker: &'static str,
    outcome: &'static str,
    weight: u8,
    confidence: u8,
    #[serde(skip_serializing_if = "String::is_empty")]
    evidence: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    suppression: Option<Suppression>,
}

/// A rule with several findings takes the worst one; its evidence is what those worst findings say.
const fn rank(state: State) -> u8 {
    match state {
        State::Fail => 3,
        State::Unknown => 2,
        State::Ok => 1,
        State::NotApplicable => 0,
    }
}

pub(crate) const fn outcome(state: State) -> &'static str {
    match state {
        State::Ok => "pass",
        State::Fail => "fail",
        State::Unknown => "unknown",
        State::NotApplicable => "n-a",
    }
}

/// One record per rule, in the order the rules first answer.
pub(crate) fn records(subject: &str, findings: &[Finding]) -> Vec<Record> {
    let mut rules: Vec<&'static str> = Vec::new();
    for finding in findings {
        if !rules.contains(&finding.rule) {
            rules.push(finding.rule);
        }
    }
    rules
        .into_iter()
        .filter_map(|rule| {
            let own = || findings.iter().filter(move |f| f.rule == rule);
            let worst = own().map(|f| f.state).max_by_key(|&state| rank(state))?;
            let evidence: Vec<&str> = own()
                .filter(|f| f.state == worst && !f.message.is_empty())
                .map(|f| f.message.as_str())
                .collect();
            Some(Record {
                subject: subject.to_owned(),
                check: format!("dev-flow-{rule}"),
                checker: CHECKER,
                outcome: outcome(worst),
                weight: WEIGHT,
                confidence: CONFIDENCE,
                evidence: evidence.join("; "),
                suppression: own().find_map(|f| f.suppression.clone()),
            })
        })
        .collect()
}

/// `owner/name` from the URL of `origin`, else the name of the repo's folder.
pub(crate) fn subject_of(checkout: &dyn Checkout, root: &Path) -> String {
    let (code, url) = checkout.git(&["config", "--get", "remote.origin.url"]);
    let named = (code == 0).then(|| owner_and_name(url.trim())).flatten();
    named.unwrap_or_else(|| {
        root.file_name().map_or_else(
            || root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    })
}

/// The last two parts of a remote URL (`scheme://host/...` or `user@host:...`); `None` for a local path.
fn owner_and_name(url: &str) -> Option<String> {
    let path = match url.split_once("://") {
        Some(("file", _)) => return None,
        Some((_, rest)) => rest.split_once('/')?.1,
        None => {
            let (host, path) = url.split_once(':')?;
            if host.contains('/') {
                return None;
            }
            path
        }
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.rsplit('/').filter(|part| !part.is_empty());
    let name = parts.next()?;
    let owner = parts.next()?;
    Some(format!("{owner}/{name}"))
}
