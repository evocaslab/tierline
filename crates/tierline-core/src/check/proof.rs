//! `proof`: whether the flow is really followed here, from the checkout and the records the caller passes.
//!
//! Six conditions, and `deferred` for a repo with tier records, each `ok`, `fail` or `unknown`. What cannot be
//! read is `unknown`, never a pass.

use std::collections::BTreeMap;

use serde_json::Value;

use super::repo::{CONFIGS, Repo, WORKFLOWS, Workflow, stem};
use super::script::{self, First, Shim};
use super::tiers::{all_recipes, commit_hooks, recipe_lines};
use super::{Checkout, Finding, MODEL_DIR, Options};
use crate::pattern::{Pattern, compile};
use crate::record::{self, CLOCK_SKEW, FULL_TIERS, HookResult, Standing};
use crate::time::{DAY, day_of, timestamp};
use crate::{budget, yaml};

/// The conditions, in the order they are printed; `deferred` only for a repo with tier records.
pub const CONDITIONS: [&str; 8] = [
    "t0", "t2", "t4", "release", "model", "time", "deferred", "periodic",
];

/// A green nightly older than this is not proof: one missed night is tolerated.
const NIGHTLY_MAX_AGE: i64 = 36 * 3600;
/// The runs of the last days that `time` judges.
const WINDOW: i64 = 7 * DAY;
/// Fewer runs of a tier are not judged: one slow run is not a slow tier.
const MIN_RUNS: usize = 5;
const TIMED_TIERS: [&str; 2] = ["commit", "landing"];

/// A markdown link to a page named `dev-flow.md`.
static FLOW_LINK: Pattern =
    Pattern::new(|| compile(r"\]\(<?((?:[^)\s>#]*/)?dev-flow\.md)>?(?:#[^)\s]*)?\)"));

/// The installed pre-commit hook of the clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hook {
    /// `git` cannot say where the hooks are.
    NoFolder,
    /// The checkout is not the top of its clone: the hooks there are the parent repo's.
    NotTheTop,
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

/// The tier records of the clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ledger {
    /// Not asked for, and the clone has none.
    Unused,
    /// Not asked for, and the clone has some.
    NotAsked,
    /// Asked for.
    Read {
        /// The notes ref.
        notes: String,
        /// The lines of its notes; `None` without the ref.
        lines: Option<String>,
        /// `commit tree time` of the default branch, newest first, first parents only; `None` when unreadable.
        history: Option<String>,
    },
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
    /// Tier records; when read, they are the timed runs instead of `runs`.
    pub records: Ledger,
    /// The repo's name, for the rows of `runs` that name one.
    pub name: String,
    /// Now, in epoch seconds.
    pub now: i64,
}

/// The findings, in the order of [`CONDITIONS`].
pub fn prove(checkout: &dyn Checkout, evidence: &Evidence) -> Vec<Finding> {
    let repo = Repo::load(checkout, &Options::default());
    let mut findings = vec![
        t0(&repo, &evidence.hook),
        t2(&repo),
        t4(&repo, &evidence.nightly_runs, evidence.now),
        release(&repo),
        model(&repo),
        time(&repo, evidence),
    ];
    findings.extend(deferred(&evidence.records, evidence.now));
    findings.extend(periodic(&repo, &evidence.records, evidence.now));
    findings
}

/// Every commit of the default branch since the last green full run is at most a night old, so that a hook a
/// selective run skipped is run within one night.
fn deferred(records: &Ledger, now: i64) -> Option<Finding> {
    const RULE: &str = "deferred";
    let (notes, lines, history) = match records {
        Ledger::Unused => return None,
        Ledger::NotAsked => {
            return Some(Finding::unknown(
                RULE,
                "there are tier records: pass --records",
            ));
        }
        Ledger::Read {
            notes,
            lines,
            history,
        } => (notes, lines, history),
    };
    let Some(lines) = lines else {
        return Some(Finding::unknown(RULE, format!("no {notes}")));
    };
    let Some(history) = history else {
        return Some(Finding::unknown(RULE, "the history cannot be read"));
    };
    let records = record::parse(lines).records;
    let mut open: Vec<(&str, i64)> = Vec::new();
    for line in history.lines() {
        let mut fields = line.split(' ');
        let (Some(commit), Some(tree), Some(at)) = (
            fields.next(),
            fields.next(),
            fields.next().and_then(|at| at.parse::<i64>().ok()),
        ) else {
            return Some(Finding::unknown(RULE, "the history cannot be read"));
        };
        let short = commit.get(..12).unwrap_or(commit);
        match record::standing(&records, tree, &FULL_TIERS, now) {
            Standing::Failed => {
                return Some(Finding::fail(
                    RULE,
                    format!("a run of {short} failed and no full pass came after it"),
                ));
            }
            Standing::Passed(run) if run.deferred.as_ref().is_some_and(Vec::is_empty) => {
                return Some(covered(short, &run.ts, &open, now));
            }
            Standing::Passed(_) | Standing::Nothing => open.push((short, at)),
        }
    }
    Some(Finding::unknown(
        RULE,
        "no commit of the default branch has a green full run",
    ))
}

/// Each periodic tier that blocks something has a pass no older than its `max-age`, and the newest record of it on
/// the default branch is not red. `None` when no tier blocks.
fn periodic(repo: &Repo<'_>, records: &Ledger, now: i64) -> Option<Finding> {
    const RULE: &str = "periodic";
    let Some(Ok(flow)) = &repo.flow else {
        return None;
    };
    let mut tiers = flow
        .periodic
        .iter()
        .filter(|(_, tier)| tier.blocks != "nothing")
        .peekable();
    tiers.peek()?;
    let (lines, history) = match records {
        Ledger::Read {
            lines: Some(lines),
            history: Some(history),
            ..
        } => (lines, history),
        Ledger::NotAsked => {
            return Some(Finding::unknown(
                RULE,
                "there are tier records: pass --records",
            ));
        }
        Ledger::Read { history: None, .. } => {
            return Some(Finding::unknown(RULE, "the history cannot be read"));
        }
        Ledger::Read { lines: None, .. } | Ledger::Unused => {
            return Some(Finding::unknown(RULE, "there are no tier records"));
        }
    };
    let records = record::parse(lines).records;
    let mut names = Vec::new();
    for (name, tier) in tiers {
        let own: Vec<_> = records
            .iter()
            .filter(|r| r.tier == *name)
            .cloned()
            .collect();
        // what the newest pass that does not count left out
        let mut missing = Vec::new();
        let newest = history.lines().find_map(|line| {
            let mut fields = line.split(' ');
            let (commit, tree) = (fields.next()?, fields.next()?);
            match record::standing(&own, tree, &[name], now) {
                Standing::Nothing => None,
                Standing::Failed => Some(Err(commit.get(..12).unwrap_or(commit))),
                Standing::Passed(run) => {
                    let left = unproven(run, &tier.covers)?;
                    if left.is_empty() {
                        return Some(Ok(timestamp(&run.ts)));
                    }
                    if missing.is_empty() {
                        missing = left;
                    }
                    None
                }
            }
        });
        let why = match newest {
            None if missing.is_empty() => {
                format!("periodic.{name} has no pass on the default branch")
            }
            None => format!(
                "periodic.{name} has no pass on the default branch: a run deferred or did not pass {}; \
                 list what the tier runs in its `covers`",
                missing.join(", ")
            ),
            Some(Err(short)) => format!("periodic.{name} failed on {short}"),
            Some(Ok(at)) => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "an age in seconds is far below 2^52"
                )]
                let age = at.map(|at| now.saturating_sub(at) as f64);
                if age.is_some_and(|age| age <= tier.max_age_s) {
                    names.push(name.as_str());
                    continue;
                }
                format!("periodic.{name}: the last pass is older than its max-age")
            }
        };
        return Some(Finding::fail(RULE, why));
    }
    Some(Finding::ok(
        RULE,
        format!("passed in time: {}", names.join(", ")),
    ))
}

/// The hooks of a tier that a passing run shows no pass for: the deferred ones it covers (all of them without
/// `covers`) and, when the run lists its hooks, each covered one without a `pass`. `None` without a `deferred` list.
fn unproven(run: &record::Record, covers: &[String]) -> Option<Vec<String>> {
    let mut left: Vec<String> = run
        .deferred
        .as_ref()?
        .iter()
        .filter(|id| covers.is_empty() || covers.contains(id))
        .cloned()
        .collect();
    if let Some(hooks) = &run.hooks {
        for id in covers {
            let passed = hooks
                .iter()
                .any(|hook| hook.id == *id && hook.result == HookResult::Pass);
            if !passed && !left.contains(id) {
                left.push(id.clone());
            }
        }
    }
    Some(left)
}

/// The answer once the last green full run is found: `open` holds the commits after it, newest first.
fn covered(commit: &str, ts: &str, open: &[(&str, i64)], now: i64) -> Finding {
    const RULE: &str = "deferred";
    let day = timestamp(ts).map_or_default(day_of);
    let last = format!("the last green full run is of {commit} ({day})");
    let Some(oldest) = open.iter().map(|(_, at)| *at).min() else {
        return Finding::ok(RULE, format!("nothing open: {last}"));
    };
    let named: Vec<&str> = open.iter().map(|(commit, _)| *commit).collect();
    let listed = format!("{} open: {}; {last}", named.len(), named.join(" "));
    if now - oldest > NIGHTLY_MAX_AGE {
        Finding::fail(RULE, format!("open longer than a night: {listed}"))
    } else {
        Finding::ok(RULE, listed)
    }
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
        Hook::NotTheTop => Finding::unknown(
            RULE,
            "not the top folder of a git clone: the installed hook is the parent repo's",
        ),
        Hook::Missing => Finding::fail(RULE, "the pre-commit hook is not installed"),
        Hook::Unreadable => Finding::unknown(RULE, "the installed hook cannot be read"),
        Hook::Script { text, executable } => match script::shim(text) {
            Shim::Runs if *executable => {
                Finding::ok(RULE, format!("{count} commit hooks, shim installed"))
            }
            Shim::Unclear if *executable => Finding::unknown(
                RULE,
                "cannot show from the text that the installed pre-commit hook runs the configured hooks",
            ),
            _ => Finding::fail(
                RULE,
                "the installed pre-commit hook does not run the configured hooks",
            ),
        },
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

/// Whether a workflow has a nightly (by its file or name, or the `nightly` job of the one `tierline ci` writes) and
/// is scheduled every day.
fn is_nightly(flow: &Workflow) -> bool {
    let own = yaml::text(yaml::get(&flow.data, "name"));
    let named = format!("{} {own}", stem(&flow.file))
        .to_lowercase()
        .contains("nightly");
    let generated = crate::ci::WORKFLOW.ends_with(&format!("/{}", flow.file))
        && flow.jobs.iter().any(|(id, _)| id == "nightly");
    if !named && !generated {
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

/// The latest finished nightly run of a workflow, started by the schedule or by hand (`workflow_dispatch`):
/// `(created, conclusion, by_hand_only)`, the last true when no scheduled run is in the record. `Err` says why the
/// record cannot tell which one that is.
fn latest<'a>(
    runs: &'a [Value],
    flow: &Workflow,
    only: bool,
) -> Result<(i64, &'a str, bool), &'static str> {
    let mut found: Option<(i64, &str)> = None;
    let mut scheduled = false;
    for run in runs
        .iter()
        .filter(|run| match run["workflowName"].as_str() {
            Some(name) => name == flow.name,
            None => only,
        })
    {
        match run["event"].as_str() {
            None => return Err("a run with no `event` in the record of"),
            Some("schedule" | "workflow_dispatch") => {}
            Some(_) => continue,
        }
        // A run that has not finished has no conclusion yet.
        let Some(conclusion) = run["conclusion"].as_str().filter(|c| !c.is_empty()) else {
            continue;
        };
        let Some(created) = run["createdAt"].as_str().and_then(timestamp) else {
            return Err("a run with no readable `createdAt` in the record of");
        };
        scheduled |= run["event"] == "schedule";
        if found.is_none_or(|(at, _)| created > at) {
            found = Some((created, conclusion));
        }
    }
    found
        .map(|(created, conclusion)| (created, conclusion, !scheduled))
        .ok_or("no finished scheduled or manual run can be read of")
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
    let mut by_hand = Vec::new();
    for flow in &found {
        let (created, conclusion, by_hand_only) = match latest(&runs, flow, found.len() == 1) {
            Ok(run) => run,
            Err(why) => return Finding::unknown(RULE, format!("{why} {}", flow.file)),
        };
        if created > now + CLOCK_SKEW && conclusion.is_empty() {
            return Finding::unknown(RULE, format!("a {} run is dated in the future", flow.file));
        }
        if conclusion != "success" {
            return Finding::fail(
                RULE,
                format!("the latest {} run is {conclusion}", flow.file),
            );
        }
        if by_hand_only {
            by_hand.push(flow.file.as_str());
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
    let mut message = format!("green: {}", names.join(", "));
    if !by_hand.is_empty() {
        message = format!(
            "{message} (warning: no scheduled run seen, started by hand: {})",
            by_hand.join(", ")
        );
    }
    Finding::ok(RULE, message)
}

/// Whether the gate is the first thing the recipe does: its first prior dependency, its first command, or the
/// first command of the script that is its first command.
fn gated(repo: &Repo<'_>, recipe: &Value) -> bool {
    let priors = recipe["priors"].as_u64().unwrap_or_default();
    if priors > 0 {
        // A dependency runs before the body, and the first one before the others.
        return recipe["dependencies"][0]["recipe"] == "q-check";
    }
    let body = recipe_lines(recipe);
    let lines = body.iter().map(String::as_str);
    match script::first(lines, recipe["shebang"].as_bool() != Some(true)) {
        First::Gate => true,
        First::Script(path) => repo
            .checkout
            .script(&path)
            .is_some_and(|text| script::first(text.lines(), false) == First::Gate),
        First::Other => false,
    }
}

/// The names a release recipe can have, the first one found is judged.
const RELEASE_RECIPES: [&str; 2] = ["release", "release-cut"];

/// The release recipe runs a gate first, or the repo shows no sign of releasing.
fn release(repo: &Repo<'_>) -> Finding {
    const RULE: &str = "release";
    let Some(found) = recipes(repo) else {
        return Finding::unknown(RULE, "the justfile cannot be parsed");
    };
    let named = RELEASE_RECIPES
        .iter()
        .find_map(|name| found.get(*name).map(|recipe| (name, recipe)));
    if let Some((name, recipe)) = named {
        return if gated(repo, recipe) {
            Finding::ok(RULE, format!("`just {name}` runs the gate first"))
        } else {
            Finding::unknown(
                RULE,
                format!("cannot show from the text that `just {name}` runs a gate"),
            )
        };
    }
    let (code, tags) = repo.checkout.git(&["tag", "-l", "v[0-9]*", "deploy-*"]);
    if code != 0 {
        return Finding::unknown(RULE, "tags cannot be read");
    }
    if let Some(tag) = tags.split_whitespace().last() {
        return Finding::fail(
            RULE,
            format!(
                "has release tags ({tag}) and no `release` or `release-cut` recipe that could refuse"
            ),
        );
    }
    if let Some(why) = tags_may_be_missing(repo.checkout) {
        return Finding::unknown(RULE, format!("no v*/deploy-* tag is seen, and {why}"));
    }
    Finding::ok(
        RULE,
        "never releases: no `release` or `release-cut` recipe and no v*/deploy-* tag in the clone",
    )
}

/// Why the clone may not hold the tags of the repo.
fn tags_may_be_missing(checkout: &dyn Checkout) -> Option<&'static str> {
    let (code, shallow) = checkout.git(&["rev-parse", "--is-shallow-repository"]);
    if code != 0 || shallow.trim() != "false" {
        return Some("the clone is shallow or its depth cannot be read");
    }
    // Exit 1: no remote has the setting.
    let (code, options) = checkout.git(&["config", "--get-regexp", r"^remote\..*\.tagopt$"]);
    (code != 1 && (code != 0 || options.contains("--no-tags")))
        .then_some("the clone does not fetch tags")
}

/// AGENTS.md links a dev-flow page of the repo that is there, and the repo has the model of its flow.
fn model(repo: &Repo<'_>) -> Finding {
    const RULE: &str = "model";
    let links: Vec<&str> = repo
        .agents
        .iter()
        .flat_map(|text| FLOW_LINK.captures_iter(text))
        .filter_map(|found| found.get(1))
        .map(|path| path.as_str())
        .collect();
    if links.is_empty() {
        return Finding::fail(RULE, "AGENTS.md does not link a dev-flow.md page");
    }
    // A page outside the checkout cannot be shown to exist.
    let local: Vec<&str> = links
        .iter()
        .copied()
        .filter(|path| {
            !path.contains(':')
                && !path.starts_with('/')
                && path.split('/').all(|part| part != "..")
        })
        .collect();
    if !local.iter().any(|path| repo.checkout.is_file(path)) {
        return match local.first() {
            Some(page) => {
                Finding::fail(RULE, format!("AGENTS.md links {page}, which is not there"))
            }
            None => Finding::unknown(RULE, "the linked dev-flow.md page is not in this repo"),
        };
    }
    let path = format!("{MODEL_DIR}/atlas.yaml");
    if !repo.checkout.is_file(&path) {
        return Finding::fail(RULE, format!("no {path}"));
    }
    Finding::ok(RULE, "page linked, model present")
}

/// The seconds of this repo's runs of one tier inside the window. A row of another repo does not count.
#[derive(Default)]
struct Runs {
    seconds: Vec<f64>,
    /// Rows that may be such a run and cannot be judged.
    unreadable: usize,
}

fn runs_of(text: &str, tier: &str, name: &str, since: i64, now: i64) -> Runs {
    let mut runs = Runs::default();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            runs.unreadable += 1;
            continue;
        };
        let Some(own_tier) = row["tier"].as_str() else {
            runs.unreadable += 1;
            continue;
        };
        let mut owners = ["slug", "repo"]
            .into_iter()
            .filter_map(|key| row[key].as_str().filter(|owner| !owner.is_empty()))
            .peekable();
        let ours = owners.peek().is_none() || owners.any(|owner| owner.eq_ignore_ascii_case(name));
        if own_tier != tier || !ours {
            continue;
        }
        let seconds = row["run_s"].as_f64().filter(|s| *s >= 0.0);
        match row["ts"].as_str().and_then(timestamp) {
            Some(ts) if ts < since => {}
            Some(ts) if ts <= now + CLOCK_SKEW => match seconds {
                Some(seconds) => runs.seconds.push(seconds),
                None => runs.unreadable += 1,
            },
            _ => runs.unreadable += 1,
        }
    }
    runs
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
    // A tier record has the fields of a timed run.
    let text = match (&evidence.records, &evidence.runs) {
        (
            Ledger::Read {
                lines: Some(lines), ..
            },
            _,
        ) => lines,
        (Ledger::Read { notes, .. }, _) => {
            return Finding::unknown(RULE, format!("no {notes}"));
        }
        (_, Record::Absent) => {
            return Finding::unknown(RULE, "no run records: pass --runs or --records");
        }
        (_, Record::Unreadable) => {
            return Finding::unknown(RULE, "the run records cannot be read");
        }
        (_, Record::Text(text)) => text,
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
        let found = runs_of(
            text,
            tier,
            &evidence.name,
            evidence.now - WINDOW,
            evidence.now,
        );
        if found.unreadable > 0 {
            short.push(format!("{tier}: {} rows cannot be read", found.unreadable));
        }
        let mut seconds = found.seconds;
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
    fn median_and_p90_of_a_list() {
        assert_eq!(median_p90(&[]), None);
        assert_eq!(median_p90(&[1.0, 2.0, 3.0, 10.0]), Some((2.5, 10.0)));
        let ten: Vec<f64> = (1..=10).map(f64::from).collect();
        assert_eq!(median_p90(&ten), Some((5.5, 9.0)));
    }
}
