//! `proof`: whether the flow is really followed here, from the checkout and the records the caller passes.
//!
//! Six conditions, each `ok`, `fail` or `unknown`. What cannot be read is `unknown`, never a pass.

use std::collections::BTreeMap;

use serde_json::Value;

use super::repo::{CONFIGS, Repo, WORKFLOWS, Workflow, stem};
use super::tiers::{all_recipes, body_lines, commit_hooks};
use super::{Checkout, Finding, MODEL_DIR, Options};
use crate::pattern::{Pattern, compile};
use crate::time::{DAY, day_of, timestamp};
use crate::{budget, yaml};

/// The conditions, in the order they are printed.
pub const CONDITIONS: [&str; 6] = ["t0", "t2", "t4", "release", "model", "time"];

/// A green nightly older than this is not proof: one missed night is tolerated.
const NIGHTLY_MAX_AGE: i64 = 36 * 3600;
/// The runs of the last days that `time` judges.
const WINDOW: i64 = 7 * DAY;
/// Fewer runs of a tier are not judged: one slow run is not a slow tier.
const MIN_RUNS: usize = 5;
const TIMED_TIERS: [&str; 2] = ["commit", "landing"];

/// A direct gate call: one of the gate recipes, or the repo's gate-record check.
static GATE_CALL: Pattern = Pattern::new(|| {
    compile(
        r"^(?:just (?:q-check|q-gate-cached|q-passed)|(?:\./)?(?:[\w.-]+/)*gate\w*\.sh passed)([ \t]+[^|;&]*)?(\|\| *exit\b.*)?$",
    )
});
static STRICT: Pattern = Pattern::new(|| compile(r"^set -\w*e"));

/// The installed pre-commit hook of the clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hook {
    /// `git` cannot say where the hooks are.
    NoFolder,
    /// There is none.
    Missing,
    /// It is there and cannot be read.
    Unreadable,
    /// Its text, and whether `git` may run it.
    Script {
        /// The text of the file.
        text: String,
        /// Whether it is executable.
        executable: bool,
    },
}

/// A record file the caller passes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// Not passed.
    Absent,
    /// Passed and cannot be read.
    Unreadable,
    /// Its text.
    Text(String),
}

/// What the checkout does not hold.
#[derive(Debug)]
pub struct Evidence {
    /// The installed commit hook.
    pub hook: Hook,
    /// The saved JSON of `gh run list` for the nightly.
    pub nightly_runs: Record,
    /// JSON lines of timed runs.
    pub runs: Record,
    /// The repo's name, for the rows of `runs` that name one.
    pub name: String,
    /// Now, in epoch seconds.
    pub now: i64,
}

/// The six findings, in the order of [`CONDITIONS`].
pub fn prove(checkout: &dyn Checkout, evidence: &Evidence) -> Vec<Finding> {
    let repo = Repo::load(checkout, &Options::default());
    vec![
        t0(&repo, &evidence.hook),
        t2(&repo),
        t4(&repo, &evidence.nightly_runs, evidence.now),
        release(&repo),
        model(&repo),
        time(&repo, evidence),
    ]
}

/// Commit hooks are configured and installed in this clone.
fn t0(repo: &Repo<'_>, hook: &Hook) -> Finding {
    const RULE: &str = "t0";
    let Some(name) = CONFIGS.into_iter().find(|p| repo.checkout.is_file(p)) else {
        return Finding::fail(RULE, "no .pre-commit-config.yaml");
    };
    if repo.config.is_none() {
        return Finding::unknown(RULE, format!("{name} cannot be read"));
    }
    let count = commit_hooks(repo);
    if count == 0 {
        return Finding::fail(RULE, format!("{name} has no commit-stage hook"));
    }
    match hook {
        Hook::NoFolder => Finding::unknown(RULE, "the hooks folder cannot be found"),
        Hook::Missing => Finding::fail(RULE, "the pre-commit hook is not installed"),
        Hook::Unreadable => Finding::unknown(RULE, "the installed hook cannot be read"),
        Hook::Script { text, executable } => {
            let calls = text
                .lines()
                .any(|line| !line.trim_start().starts_with('#') && line.contains("hook-impl"));
            if calls && *executable {
                Finding::ok(RULE, format!("{count} commit hooks, shim installed"))
            } else {
                Finding::fail(
                    RULE,
                    "the installed pre-commit hook does not run the configured hooks",
                )
            }
        }
    }
}

/// Every recipe of the repo's justfile; `None` when it cannot be parsed.
fn recipes<'a>(repo: &'a Repo<'_>) -> Option<BTreeMap<String, &'a Value>> {
    let mut found = BTreeMap::new();
    all_recipes(repo.dump.as_ref()?, "", &mut found);
    Some(found)
}

/// The landing gate exists.
fn t2(repo: &Repo<'_>) -> Finding {
    const RULE: &str = "t2";
    match recipes(repo) {
        None => Finding::unknown(RULE, "the justfile cannot be parsed"),
        Some(found) if found.contains_key("q-check") => Finding::ok(RULE, "`just q-check` exists"),
        Some(_) => Finding::fail(RULE, "no `just q-check`, the landing gate"),
    }
}

/// Whether a workflow calls itself nightly and is scheduled every day.
fn is_nightly(flow: &Workflow) -> bool {
    let own = yaml::text(yaml::get(&flow.data, "name"));
    if !format!("{} {own}", stem(&flow.file))
        .to_lowercase()
        .contains("nightly")
    {
        return false;
    }
    let on = yaml::get(&flow.data, "on");
    yaml::items(on.and_then(|on| yaml::get(on, "schedule")))
        .iter()
        .any(|entry| {
            let cron = yaml::text(yaml::get(entry, "cron"));
            let fields: Vec<&str> = cron.split_whitespace().collect();
            matches!(fields.as_slice(), [_, _, "*", "*", "*"])
        })
}

/// The latest finished run of a workflow: `(created, conclusion)`.
fn latest<'a>(runs: &'a [Value], flow: &Workflow, only: bool) -> Option<(i64, &'a str)> {
    runs.iter()
        .filter(|run| match run["workflowName"].as_str() {
            Some(name) => name == flow.name,
            None => only,
        })
        .filter_map(|run| {
            Some((
                timestamp(run["createdAt"].as_str()?)?,
                run["conclusion"].as_str()?,
            ))
        })
        .filter(|(_, conclusion)| !conclusion.is_empty())
        .max_by_key(|(created, _)| *created)
}

/// A nightly is scheduled and its latest run is green and recent.
fn t4(repo: &Repo<'_>, record: &Record, now: i64) -> Finding {
    const RULE: &str = "t4";
    let found: Vec<&Workflow> = repo.workflows.iter().filter(|w| is_nightly(w)).collect();
    if found.is_empty() {
        return Finding::unknown(RULE, format!("no daily `nightly` workflow in {WORKFLOWS}"));
    }
    let text = match record {
        Record::Absent => {
            return Finding::unknown(RULE, "no nightly record: pass --nightly-runs");
        }
        Record::Unreadable => {
            return Finding::unknown(RULE, "the nightly record cannot be read");
        }
        Record::Text(text) => text,
    };
    let Ok(runs) = serde_json::from_str::<Vec<Value>>(text) else {
        return Finding::unknown(RULE, "the nightly record is not a JSON list");
    };
    for flow in &found {
        let Some((created, conclusion)) = latest(&runs, flow, found.len() == 1) else {
            return Finding::unknown(
                RULE,
                format!("no finished scheduled run of {} can be read", flow.file),
            );
        };
        if conclusion != "success" {
            return Finding::fail(
                RULE,
                format!("the latest {} run is {conclusion}", flow.file),
            );
        }
        if now - created > NIGHTLY_MAX_AGE {
            return Finding::fail(
                RULE,
                format!(
                    "the latest green {} run is old ({})",
                    flow.file,
                    day_of(created)
                ),
            );
        }
    }
    let names: Vec<&str> = found.iter().map(|w| w.file.as_str()).collect();
    Finding::ok(RULE, format!("green: {}", names.join(", ")))
}

fn gates<'a>(mut lines: impl Iterator<Item = &'a str>) -> bool {
    lines.any(|line| GATE_CALL.is_match(line.trim()))
}

/// Whether the recipe cannot go on without the gate: a prior dependency, a body line or a `set -e` script.
fn gated(repo: &Repo<'_>, recipe: &Value) -> bool {
    let priors = recipe["priors"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or_default();
    if recipe["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .take(priors)
        .any(|d| d["recipe"] == "q-check")
    {
        return true;
    }
    let body = body_lines(recipe);
    let strict =
        recipe["shebang"].as_bool() != Some(true) || body.iter().any(|l| STRICT.is_match(l));
    if strict && gates(body.iter().map(String::as_str)) {
        return true;
    }
    body.iter()
        .flat_map(|line| line.split_whitespace())
        .filter(|word| {
            std::path::Path::new(word)
                .extension()
                .is_some_and(|e| e == "sh")
        })
        .filter_map(|word| repo.checkout.script(word))
        .any(|script| script.lines().any(|l| STRICT.is_match(l)) && gates(script.lines()))
}

/// `just release` runs a gate first, or the repo shows no sign of releasing.
fn release(repo: &Repo<'_>) -> Finding {
    const RULE: &str = "release";
    let Some(found) = recipes(repo) else {
        return Finding::unknown(RULE, "the justfile cannot be parsed");
    };
    if let Some(recipe) = found.get("release") {
        return if gated(repo, recipe) {
            Finding::ok(RULE, "`just release` runs the gate first")
        } else {
            Finding::unknown(
                RULE,
                "cannot show from the text that `just release` runs a gate",
            )
        };
    }
    let (code, tags) = repo.checkout.git(&["tag", "-l", "v[0-9]*", "deploy-*"]);
    if code != 0 {
        return Finding::unknown(RULE, "tags cannot be read");
    }
    tags.split_whitespace().last().map_or_else(
        || {
            Finding::ok(
                RULE,
                "never releases: no `release` recipe and no v*/deploy-* tag in the clone",
            )
        },
        |tag| {
            Finding::fail(
                RULE,
                format!("has release tags ({tag}) and no `release` recipe that could refuse"),
            )
        },
    )
}

/// AGENTS.md links the dev-flow page and the repo has the model of its flow.
fn model(repo: &Repo<'_>) -> Finding {
    const RULE: &str = "model";
    if !repo
        .agents
        .as_ref()
        .is_some_and(|text| text.contains("dev-flow.md"))
    {
        return Finding::fail(RULE, "AGENTS.md does not link a dev-flow.md page");
    }
    let path = format!("{MODEL_DIR}/atlas.yaml");
    if !repo.checkout.is_file(&path) {
        return Finding::fail(RULE, format!("no {path}"));
    }
    Finding::ok(RULE, "page linked, model present")
}

/// The seconds of this repo's runs of one tier inside the window. A row of another repo does not count.
fn runs_of(text: &str, tier: &str, name: &str, since: i64) -> Vec<f64> {
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|row| row["tier"] == tier)
        .filter(|row| {
            let mut owners = ["slug", "repo"]
                .into_iter()
                .filter_map(|key| row[key].as_str().filter(|owner| !owner.is_empty()))
                .peekable();
            owners.peek().is_none() || owners.any(|owner| owner.eq_ignore_ascii_case(name))
        })
        .filter(|row| {
            row["ts"]
                .as_str()
                .and_then(timestamp)
                .is_some_and(|ts| ts >= since)
        })
        .filter_map(|row| row["run_s"].as_f64())
        .collect()
}

/// The median of sorted values, and the nearest-rank p90.
fn median_p90(sorted: &[f64]) -> Option<(f64, f64)> {
    let high = *sorted.get(sorted.len() / 2)?;
    let low = *sorted.get(sorted.len().saturating_sub(1) / 2)?;
    let p90 = *sorted.get((sorted.len() * 9).div_ceil(10).saturating_sub(1))?;
    Some((f64::midpoint(low, high), p90))
}

/// Commit and landing runs of the last 7 days are within their limits; too few runs never pass.
fn time(repo: &Repo<'_>, evidence: &Evidence) -> Finding {
    const RULE: &str = "time";
    let text = match &evidence.runs {
        Record::Absent => return Finding::unknown(RULE, "no run records: pass --runs"),
        Record::Unreadable => return Finding::unknown(RULE, "the run records cannot be read"),
        Record::Text(text) => text,
    };
    let flow = match &repo.flow {
        Some(Ok(flow)) => Some(flow),
        Some(Err(error)) => return Finding::unknown(RULE, error.to_string()),
        None => None,
    };
    let (mut over, mut short, mut good) = (Vec::new(), Vec::new(), Vec::new());
    for tier in TIMED_TIERS {
        let limit = match budget::limit(tier, flow) {
            Ok((limit, _)) => limit,
            Err(error) => return Finding::unknown(RULE, error.to_string()),
        };
        let mut seconds = runs_of(text, tier, &evidence.name, evidence.now - WINDOW);
        seconds.sort_by(f64::total_cmp);
        let runs = seconds.len();
        match median_p90(&seconds) {
            Some((median, p90)) if runs >= MIN_RUNS => {
                let line = format!(
                    "{tier} median {median:.1} s, p90 {p90:.1} s of {limit} s over {runs} runs"
                );
                if median > limit || p90 > limit * budget::KILL_FACTOR {
                    over.push(line);
                } else {
                    good.push(line);
                }
            }
            _ => short.push(format!("{tier}: {runs} runs, under {MIN_RUNS}")),
        }
    }
    if !over.is_empty() {
        Finding::fail(RULE, format!("over the time budget: {}", over.join("; ")))
    } else if !short.is_empty() {
        Finding::unknown(RULE, format!("not judged: {}", short.join("; ")))
    } else {
        Finding::ok(RULE, good.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_call_stops_the_release_only_when_nothing_swallows_its_failure() {
        for line in [
            "just q-check",
            "just q-gate-cached /tmp/log",
            "scripts/quality/gate.sh passed || exit 1",
        ] {
            assert!(gates([line].into_iter()), "{line}");
        }
        for line in [
            "just q-check || true",
            "just q-check; echo",
            "just q-checks",
            "echo just q-check",
        ] {
            assert!(!gates([line].into_iter()), "{line}");
        }
    }

    #[test]
    fn median_and_p90_of_a_list() {
        assert_eq!(median_p90(&[]), None);
        assert_eq!(median_p90(&[1.0, 2.0, 3.0, 10.0]), Some((2.5, 10.0)));
        let ten: Vec<f64> = (1..=10).map(f64::from).collect();
        assert_eq!(median_p90(&ten), Some((5.5, 9.0)));
    }
}
