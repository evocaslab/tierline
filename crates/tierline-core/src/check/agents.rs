//! `agents`: the repo names its kind and AGENTS.md links the dev-flow page.

use super::{Finding, is_kind, repo::Repo};
use crate::flow;

const RULE: &str = "agents";

pub(super) fn check(repo: &Repo<'_>) -> Vec<Finding> {
    let refused = match &repo.flow {
        Some(Err(error)) => Some(error.to_string()),
        _ => None,
    };
    let mut out: Vec<Finding> = refused
        .iter()
        .map(|why| Finding::fail(RULE, why.as_str()))
        .collect();
    let Some(agents) = &repo.agents else {
        out.push(Finding::fail(RULE, "no AGENTS.md"));
        return out;
    };
    if repo.named_kind.is_empty() {
        if refused.is_none() {
            out.push(Finding::fail(
                RULE,
                "AGENTS.md does not name the repo kind (a line `dev-flow: <kind>`)",
            ));
        }
    } else if !is_kind(&repo.named_kind) {
        out.push(Finding::fail(
            RULE,
            format!(
                "unknown kind `{}` (one of {})",
                repo.named_kind,
                flow::KINDS.join(", ")
            ),
        ));
    }
    if !agents.contains("dev-flow.md") {
        out.push(Finding::fail(
            RULE,
            "AGENTS.md does not link a dev-flow.md page",
        ));
    }
    if out.is_empty() {
        out.push(Finding::ok(RULE, repo.named_kind.as_str()));
    }
    out
}
