//! `diagram`: the Atlas model of the flow exists, passes `atlas check` and is current: not older than what it shows,
//! or proven current by the hook that `[diagram] current-by` names (a generator check compares content, not dates).
//! A commit that only moves versions or SHA pins does not age the model, and a staged model counts as the newest.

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

/// Whether `commit` differs from `parent` under `path` in versions and SHA pins only, or not at all.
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
    let blank = if path == WORKFLOWS {
        pins::workflow
    } else {
        pins::config
    };
    // An added or removed file cannot be shown on one side.
    let read = |rev: &str, name: &str| {
        let (code, text) = repo.checkout.git(&["show", &format!("{rev}:{name}")]);
        (code == 0).then(|| blank(&text))
    };
    code == 0
        && names
            .lines()
            .all(|name| read(parent, name).is_some_and(|old| read(commit, name) == Some(old)))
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
    use super::*;

    #[test]
    fn unix_time_is_written_in_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc(1_896_170_400), "2030-02-01 10:00 UTC");
        assert_eq!(utc(951_827_696), "2000-02-29 12:34 UTC");
    }
}
