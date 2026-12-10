//! `ci`: no empty workflows folder in a repo that ships; each required check is a job of a landing-tier workflow.

use super::Finding;
use super::repo::{Repo, WORKFLOWS, Workflow};

const RULE: &str = "ci";
pub(super) const LANDING_EVENTS: [&str; 4] =
    ["pull_request", "pull_request_target", "merge_group", "push"];

/// Whether a required check comes from a job of `flow` (matrix and reusable-workflow suffixes cut).
fn job_matches(required: &str, flow: &Workflow) -> bool {
    let cut = |at: &str| required.split(at).next().unwrap_or(required);
    let wanted = [required, cut(" ("), cut(" / ")];
    flow.jobs
        .iter()
        .flat_map(|(id, name)| [id, name])
        .any(|part| {
            let plain = part.split(" ${{").next().unwrap_or(part);
            wanted.contains(&part.as_str()) || wanted.contains(&plain)
        })
}

/// Whether a workflow runs in the landing tier.
pub(super) fn lands(flow: &Workflow) -> bool {
    flow.events
        .iter()
        .any(|e| LANDING_EVENTS.contains(&e.as_str()))
}

pub(super) fn check(repo: &Repo<'_>, required: Option<&[String]>) -> Vec<Finding> {
    let mut out = Vec::new();
    if repo.checkout.is_dir(WORKFLOWS) && repo.workflows.is_empty() {
        if repo.kind.is_empty() {
            out.push(Finding::unknown(
                RULE,
                format!("{WORKFLOWS} is empty and the repo kind is not known"),
            ));
        } else if repo.kind != "notes" {
            out.push(Finding::fail(
                RULE,
                format!("{WORKFLOWS} is empty in a repo that ships"),
            ));
        }
    }
    for name in required.unwrap_or_default() {
        let flows: Vec<&Workflow> = repo
            .workflows
            .iter()
            .filter(|f| job_matches(name, f))
            .collect();
        if flows.is_empty() {
            out.push(Finding::fail(
                RULE,
                format!("required check `{name}` matches no workflow job"),
            ));
        } else if !flows.into_iter().any(lands) {
            out.push(Finding::fail(
                RULE,
                format!("required check `{name}` is not a job of a landing-tier workflow"),
            ));
        }
    }
    if out.is_empty() && required.is_none() && !repo.workflows.is_empty() {
        return vec![Finding::unknown(
            RULE,
            "the required check names were not read (--required or --required-file)",
        )];
    }
    if out.is_empty() {
        out.push(Finding::ok(RULE, ""));
    }
    out
}
