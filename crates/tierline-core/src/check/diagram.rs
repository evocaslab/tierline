//! `diagram`: the Atlas model of the flow exists, passes `atlas check` and is current: not older than what it shows,
//! or proven current by the hook that `[diagram] current-by` names (a generator check compares content, not dates).
//! A commit that only moves versions, SHA pins, or non-structural workflow fields (cache steps, `with:` options,
//! `retention-days`, comments) does not age the model, and a staged model counts as the newest.

use std::collections::BTreeMap;

use yaml_rust2::Yaml;

use super::repo::{CONFIGS, Repo, WORKFLOWS};
use super::{Finding, MODEL_DIR, pins};
use crate::yaml;

const RULE: &str = "diagram";

/// `YYYY-MM-DD HH:MM UTC` of a Unix time (the civil-from-days algorithm).
fn utc(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// The commit time of the last change of `path`, 0 without one, `None` when git cannot say.
fn last_change(repo: &Repo<'_>, path: &str) -> Option<i64> {
    let (code, out) = repo
        .checkout
        .git(&["log", "-1", "--format=%ct", "--", path]);
    if code != 0 {
        return None;
    }
    let out = out.trim();
    if out.is_empty() {
        Some(0)
    } else {
        out.parse().ok()
    }
}

/// Canonical YAML value for comparing `on:` triggers regardless of key order, formatting, or comments.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CanonicalYaml {
    Null,
    Bool(bool),
    Int(i64),
    Text(String),
    List(Vec<Self>),
    Map(BTreeMap<String, Self>),
}

impl CanonicalYaml {
    fn from_yaml(value: &Yaml) -> Self {
        match value {
            Yaml::Null | Yaml::BadValue | Yaml::Alias(_) => Self::Null,
            Yaml::Boolean(b) => Self::Bool(*b),
            Yaml::Integer(i) => Self::Int(*i),
            Yaml::String(s) | Yaml::Real(s) => Self::Text(s.clone()),
            Yaml::Array(items) => Self::List(items.iter().map(Self::from_yaml).collect()),
            Yaml::Hash(map) => Self::Map(
                map.iter()
                    .map(|(k, v)| (yaml::text(Some(k)), Self::from_yaml(v)))
                    .collect(),
            ),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum StepSignature {
    Uses(String),
    Run(String),
}

/// What decides whether a job or step runs and whether its failure counts: a gate switched off by one of these is a
/// structural change.
#[derive(Debug, PartialEq, Eq)]
struct Guard {
    condition: CanonicalYaml,
    continue_on_error: CanonicalYaml,
}

impl Guard {
    fn of(node: &Yaml) -> Self {
        let field =
            |name| yaml::get(node, name).map_or(CanonicalYaml::Null, CanonicalYaml::from_yaml);
        Self {
            condition: field("if"),
            continue_on_error: field("continue-on-error"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct JobSignature {
    needs: Vec<String>,
    guard: Guard,
    uses: String,
    steps: Vec<(StepSignature, Guard)>,
}

/// Structural signature of a GitHub Actions workflow: `on:` triggers, job IDs and dependencies, `if:` and
/// `continue-on-error:` of jobs and steps, reusable workflow calls, non-cache `uses:` actions (a SHA or
/// version bump aside), and `run:` commands (without package version pins). Non-structural fields (`with:`, `retention-days`,
/// cache steps, comments, SHA pins) are excluded.
#[derive(Debug, PartialEq, Eq)]
struct WorkflowSignature {
    on: CanonicalYaml,
    jobs: BTreeMap<String, JobSignature>,
}

/// An action or reusable workflow reference with its ref reduced to its kind, so that a bump is not a change and
/// unpinning is: a full commit SHA is `@sha`, a version tag `@version`, any other ref stays.
fn unbumped(action: &str) -> String {
    let action = action.trim();
    let Some((name, reference)) = action.split_once('@') else {
        return action.to_owned();
    };
    let kind = if reference.len() == 40 && reference.bytes().all(|b| b.is_ascii_hexdigit()) {
        "sha"
    } else if reference
        .trim_start_matches('v')
        .starts_with(|c: char| c.is_ascii_digit())
    {
        "version"
    } else {
        reference
    };
    format!("{name}@{kind}")
}

/// Whether `action` is a cache step that does not alter dev-flow tiers or gates.
fn is_cache_action(action: &str) -> bool {
    let name = action.split_once('@').map_or(action, |(name, _)| name);
    let lower = name.to_ascii_lowercase();
    lower == "actions/cache"
        || lower.starts_with("actions/cache/")
        || lower
            .rsplit('/')
            .next()
            .is_some_and(|repo| repo.contains("cache"))
}

fn normalize_run(text: &str) -> String {
    let blanked = pins::blank_run(text);
    blanked
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end_matches('\n')
        .to_owned()
}

fn job_signature(job: &Yaml) -> JobSignature {
    let needs = match yaml::get(job, "needs") {
        Some(Yaml::Array(list)) => list.iter().map(|item| yaml::text(Some(item))).collect(),
        Some(other) => {
            let single = yaml::text(Some(other));
            if single.is_empty() {
                Vec::new()
            } else {
                vec![single]
            }
        }
        None => Vec::new(),
    };
    let uses = unbumped(&yaml::text(yaml::get(job, "uses")));
    let mut steps = Vec::new();
    for step in yaml::items(yaml::get(job, "steps")) {
        let step_uses = yaml::text(yaml::get(step, "uses"));
        if step_uses.is_empty() {
            let step_run = yaml::text(yaml::get(step, "run"));
            if !step_run.is_empty() {
                steps.push((
                    StepSignature::Run(normalize_run(&step_run)),
                    Guard::of(step),
                ));
            }
        } else {
            let action = unbumped(&step_uses);
            if !is_cache_action(&action) {
                steps.push((StepSignature::Uses(action), Guard::of(step)));
            }
        }
    }
    JobSignature {
        needs,
        guard: Guard::of(job),
        uses,
        steps,
    }
}

fn workflow_signature(text: &str) -> Option<WorkflowSignature> {
    let doc = yaml::parse(text)?;
    let on = yaml::get(&doc, "on").map_or(CanonicalYaml::Null, CanonicalYaml::from_yaml);
    let jobs = yaml::get(&doc, "jobs")
        .and_then(Yaml::as_hash)
        .map_or_else(BTreeMap::new, |map| {
            map.iter()
                .map(|(k, v)| (yaml::text(Some(k)), job_signature(v)))
                .collect()
        });
    Some(WorkflowSignature { on, jobs })
}

/// Whether `commit` differs from `parent` under `path` only in non-structural ways (pins, or for workflows,
/// non-structural fields like cache steps, `with:` options, `retention-days`, and comments), or not at all.
fn same_but_pins(repo: &Repo<'_>, parent: &str, commit: &str, path: &str) -> bool {
    let (code, names) = repo.checkout.git(&[
        "diff",
        "--name-only",
        "--no-renames",
        parent,
        commit,
        "--",
        path,
    ]);
    // An added or removed file cannot be shown on one side.
    let same = |name: &str| -> bool {
        let (code_old, old_text) = repo.checkout.git(&["show", &format!("{parent}:{name}")]);
        let (code_new, new_text) = repo.checkout.git(&["show", &format!("{commit}:{name}")]);
        if code_old != 0 || code_new != 0 {
            return false;
        }
        same_text(path, &old_text, &new_text)
    };
    code == 0 && names.lines().all(same)
}

/// Whether two texts of a file under `path` differ in pins or non-structural fields only, or not at all.
fn same_text(path: &str, old_text: &str, new_text: &str) -> bool {
    if path == WORKFLOWS {
        match (workflow_signature(old_text), workflow_signature(new_text)) {
            (Some(old), Some(new)) => old == new,
            _ => pins::workflow(old_text) == pins::workflow(new_text),
        }
    } else {
        pins::config(old_text) == pins::config(new_text)
    }
}

/// The first file under `path` whose staged change is more than pins (a file added or removed counts), if any.
fn staged_flow_change(repo: &Repo<'_>, path: &str) -> Option<String> {
    repo.checkout
        .staged_changes(path)
        .into_iter()
        .find(|(_, old, new)| match (old, new) {
            (Some(old), Some(new)) => !same_text(path, old, new),
            _ => true,
        })
        .map(|(name, _, _)| name)
}

/// The time of a commit after `since` that changed `path` in more than pins, 0 without one, `None` when git cannot
/// say. A merge that matches one parent brings no change of its own: that parent's commits are listed too.
fn flow_change(repo: &Repo<'_>, path: &str, since: i64) -> Option<i64> {
    let (code, out) = repo
        .checkout
        .git(&["log", "--format=%ct %H %P", "--", path]);
    if code != 0 {
        return None;
    }
    for line in out.lines() {
        let mut words = line.split_whitespace();
        let when: i64 = words.next()?.parse().ok()?;
        let commit = words.next()?;
        if when > since && !words.any(|parent| same_but_pins(repo, parent, commit, path)) {
            return Some(when);
        }
    }
    Some(0)
}

fn model_age(repo: &Repo<'_>) -> Option<Finding> {
    let (code, shallow) = repo.checkout.git(&["rev-parse", "--is-shallow-repository"]);
    if code != 0 || shallow.trim() != "false" {
        return Some(Finding::unknown(
            RULE,
            "no full git history, the model's age is not checked",
        ));
    }
    // A staged model is newer than every commit.
    if repo.checkout.staged(MODEL_DIR) {
        return None;
    }
    // A staged change of the flow without a staged model is stale before it is committed.
    for path in CONFIGS.into_iter().chain([WORKFLOWS]) {
        if let Some(name) = staged_flow_change(repo, path) {
            return Some(Finding::fail(
                RULE,
                format!("{MODEL_DIR} is older than the staged change of {name}"),
            ));
        }
    }
    let model = last_change(repo, MODEL_DIR);
    for path in CONFIGS.into_iter().chain([WORKFLOWS]) {
        let Some(model) = model else {
            return Some(Finding::unknown(RULE, "git history cannot be read"));
        };
        if model == 0 {
            continue;
        }
        let Some(changed) = flow_change(repo, path, model) else {
            return Some(Finding::unknown(RULE, "git history cannot be read"));
        };
        if changed != 0 {
            let when = utc(changed);
            return Some(Finding::fail(
                RULE,
                format!("{MODEL_DIR} is older than {path} (changed {when})"),
            ));
        }
    }
    None
}

fn atlas(repo: &Repo<'_>) -> Option<Finding> {
    match repo.checkout.atlas_check() {
        None => Some(Finding::unknown(
            RULE,
            "no atlas binary, the model is not checked",
        )),
        Some(0) => None,
        Some(1) => Some(Finding::fail(
            RULE,
            format!("`atlas check {MODEL_DIR}` fails"),
        )),
        Some(code) => Some(Finding::unknown(
            RULE,
            format!("`atlas check` exited {code}"),
        )),
    }
}

/// Whether a commit-time or landing hook has the id or alias.
fn has_hook(repo: &Repo<'_>, wanted: &str) -> bool {
    let default = repo.default_stages();
    repo.hooks().into_iter().any(|hook| {
        let named = ["id", "alias"]
            .into_iter()
            .any(|key| yaml::text(yaml::get(hook, key)) == wanted);
        let mut stages: Vec<String> = yaml::items(yaml::get(hook, "stages"))
            .iter()
            .map(|s| yaml::text(Some(s)))
            .collect();
        if stages.is_empty() {
            stages.clone_from(&default);
        }
        named && (stages.is_empty() || stages.iter().any(|s| s != "manual"))
    })
}

/// The model is current: by the named hook, else by commit dates.
fn current(repo: &Repo<'_>) -> Option<Finding> {
    let named = match &repo.flow {
        Some(Ok(file)) => file.diagram_current_by.as_str(),
        _ => "",
    };
    if named.is_empty() {
        return model_age(repo);
    }
    (!has_hook(repo, named)).then(|| {
        Finding::fail(
            RULE,
            format!(
                "`[diagram] current-by` names hook `{named}`, which no commit or landing stage runs"
            ),
        )
    })
}

pub(super) fn check(repo: &Repo<'_>) -> Vec<Finding> {
    let model = format!("{MODEL_DIR}/atlas.yaml");
    if !repo.checkout.is_file(&model) {
        return vec![Finding::fail(RULE, format!("no {model}"))];
    }
    let mut out: Vec<Finding> = [atlas(repo), current(repo)].into_iter().flatten().collect();
    if out.is_empty() {
        out.push(Finding::ok(RULE, ""));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::super::{Checkout, Options, State};
    use super::*;

    const SHA_A: &str = "1111111111111111111111111111111111111111";
    const SHA_B: &str = "2222222222222222222222222222222222222222";
    const SHA_C: &str = "3333333333333333333333333333333333333333";

    type StagedChange = (String, Option<String>, Option<String>);

    struct FakeCheckout {
        diff_names: String,
        revs: HashMap<String, String>,
        staged: Vec<StagedChange>,
    }

    impl Checkout for FakeCheckout {
        fn staged_changes(&self, path: &str) -> Vec<StagedChange> {
            let wanted = path.trim_end_matches('/');
            self.staged
                .iter()
                .filter(|(name, _, _)| name.starts_with(wanted))
                .cloned()
                .collect()
        }

        fn read(&self, path: &str) -> Option<String> {
            let _ = path;
            None
        }

        fn read_strict(&self, path: &str) -> Option<Result<String, String>> {
            let _ = path;
            None
        }

        fn is_file(&self, path: &str) -> bool {
            path == format!("{MODEL_DIR}/atlas.yaml")
        }

        fn is_dir(&self, path: &str) -> bool {
            let _ = path;
            false
        }

        fn files_in(&self, path: &str) -> Vec<String> {
            let _ = path;
            Vec::new()
        }

        fn folders_in(&self, path: &str) -> Result<Vec<String>, String> {
            let _ = path;
            Ok(Vec::new())
        }

        fn script(&self, word: &str) -> Option<String> {
            let _ = word;
            None
        }

        fn git(&self, args: &[&str]) -> (i32, String) {
            match args {
                ["rev-parse", "--is-shallow-repository"] => (0, "false\n".to_owned()),
                ["log", "-1", "--format=%ct", "--", MODEL_DIR] => (0, "1000\n".to_owned()),
                ["log", "--format=%ct %H %P", "--", WORKFLOWS] => (0, "2000 c2 c1\n".to_owned()),
                ["log", "--format=%ct %H %P", "--", _] => (0, String::new()),
                [
                    "diff",
                    "--name-only",
                    "--no-renames",
                    "c1",
                    "c2",
                    "--",
                    WORKFLOWS,
                ] => (0, self.diff_names.clone()),
                ["show", spec] => match self.revs.get(*spec) {
                    Some(text) => (0, text.clone()),
                    None => (128, String::new()),
                },
                _ => (1, String::new()),
            }
        }

        fn just_dump(&self) -> Option<serde_json::Value> {
            None
        }

        fn atlas_check(&self) -> Option<i32> {
            Some(0)
        }
    }

    fn run_diagram_check(diff_names: &str, old: Option<&str>, new: Option<&str>) -> Vec<Finding> {
        let mut revs = HashMap::new();
        let file = diff_names.lines().next().unwrap_or_default();
        if let Some(text) = old {
            revs.insert(format!("c1:{file}"), text.to_owned());
        }
        if let Some(text) = new {
            revs.insert(format!("c2:{file}"), text.to_owned());
        }
        let checkout = FakeCheckout {
            diff_names: format!("{diff_names}\n"),
            revs,
            staged: Vec::new(),
        };
        let repo = Repo::load(&checkout, &Options::default());
        check(&repo)
    }

    fn run_staged_check(staged: Vec<StagedChange>) -> Vec<Finding> {
        let checkout = FakeCheckout {
            diff_names: String::new(),
            revs: HashMap::new(),
            staged,
        };
        let repo = Repo::load(&checkout, &Options::default());
        check(&repo)
    }

    #[test]
    fn staged_workflow_change_without_the_model_fails_before_the_commit() {
        let base = "name: CI\non: [push]\njobs:\n  gate:\n    runs-on: x\n    steps:\n      - run: just q-check\n";
        let file = ".github/workflows/ci.yml".to_owned();
        let structural = base.replace("on: [push]", "on: [push, schedule]");
        let pins = format!("# note\n{base}");

        let failed = run_staged_check(vec![(
            file.clone(),
            Some(base.to_owned()),
            Some(structural),
        )]);
        assert_eq!(failed[0].state, State::Fail);

        let added = run_staged_check(vec![(file.clone(), None, Some(base.to_owned()))]);
        assert_eq!(added[0].state, State::Fail);

        let quiet = run_staged_check(vec![(file, Some(base.to_owned()), Some(pins))]);
        assert_eq!(quiet, vec![Finding::ok(RULE, "")]);
    }

    #[test]
    fn unix_time_is_written_in_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc(1_896_170_400), "2030-02-01 10:00 UTC");
        assert_eq!(utc(951_827_696), "2000-02-29 12:34 UTC");
    }

    #[test]
    fn non_structural_workflow_edits_do_not_age_model() {
        let old = format!(
            "name: CI\non: [push, pull_request]\njobs:\n  gate:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@{SHA_A} # v4\n      - uses: astral-sh/setup-uv@{SHA_B} # v5\n      - run: pipx run --spec evocaslab-tierline==0.4.0 tierline check\n      - run: just q-check\n      - uses: actions/upload-artifact@{SHA_C} # v4\n        with:\n          name: logs\n"
        );
        let new = format!(
            "name: CI\non: [push, pull_request]\njobs:\n  gate:\n    runs-on: ubuntu-latest\n    steps:\n      # Dependabot SHA bump + cache + retention-days\n      - uses: actions/checkout@{SHA_B} # v4.2.0\n      - uses: astral-sh/setup-uv@{SHA_C} # v6.0.0\n        with:\n          enable-cache: true\n      - uses: Swatinem/rust-cache@{SHA_A} # v2\n      - run: pipx run --spec evocaslab-tierline==0.5.0 tierline check\n      - run: just q-check\n      - uses: actions/upload-artifact@{SHA_C} # v4\n        with:\n          name: logs\n          retention-days: 14\n"
        );
        let findings = run_diagram_check(".github/workflows/ci.yml", Some(&old), Some(&new));
        assert_eq!(findings, vec![Finding::ok(RULE, "")]);
    }

    #[test]
    fn structural_workflow_edits_still_fail_staleness() {
        let base = format!(
            "name: CI\non: [push, pull_request]\njobs:\n  gate:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@{SHA_A} # v4\n      - run: just q-check\n"
        );

        // Adding a workflow file fails.
        let added_file = run_diagram_check(".github/workflows/nightly.yml", None, Some(&base));
        assert_eq!(added_file[0].state, State::Fail);

        // Removing a workflow file fails.
        let removed_file = run_diagram_check(".github/workflows/ci.yml", Some(&base), None);
        assert_eq!(removed_file[0].state, State::Fail);

        // Adding a trigger fails.
        let added_trigger = base.replace(
            "on: [push, pull_request]",
            "on: [push, pull_request, schedule]",
        );
        let trigger_findings = run_diagram_check(
            ".github/workflows/ci.yml",
            Some(&base),
            Some(&added_trigger),
        );
        assert_eq!(trigger_findings[0].state, State::Fail);

        // Adding a gate job fails.
        let added_job = format!(
            "{base}  lint:\n    runs-on: ubuntu-latest\n    steps:\n      - run: just q-lint\n"
        );
        let job_findings =
            run_diagram_check(".github/workflows/ci.yml", Some(&base), Some(&added_job));
        assert_eq!(job_findings[0].state, State::Fail);

        // Changing a gate command fails.
        let changed_cmd = base.replace("run: just q-check", "run: just q-fast");
        let cmd_findings =
            run_diagram_check(".github/workflows/ci.yml", Some(&base), Some(&changed_cmd));
        assert_eq!(cmd_findings[0].state, State::Fail);

        // Switching the gate off, or letting it fail, fails.
        for guard in ["if: false", "continue-on-error: true"] {
            let off = base.replace(
                "- run: just q-check",
                &format!("- run: just q-check\n        {guard}"),
            );
            let findings = run_diagram_check(".github/workflows/ci.yml", Some(&base), Some(&off));
            assert_eq!(findings[0].state, State::Fail, "{guard}");
        }
    }
}
