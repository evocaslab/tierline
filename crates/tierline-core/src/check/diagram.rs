//! `diagram`: the Atlas model of the flow exists, passes `atlas check` and is current: not older than what it shows,
//! or proven current by the hook that `[diagram] current-by` names (a generator check compares content, not dates).

use super::repo::{CONFIGS, Repo, WORKFLOWS};
use super::{Finding, MODEL_DIR};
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

fn model_age(repo: &Repo<'_>) -> Option<Finding> {
    let (code, shallow) = repo.checkout.git(&["rev-parse", "--is-shallow-repository"]);
    if code != 0 || shallow.trim() != "false" {
        return Some(Finding::unknown(
            RULE,
            "no full git history, the model's age is not checked",
        ));
    }
    let model = last_change(repo, MODEL_DIR);
    for path in CONFIGS.into_iter().chain([WORKFLOWS]) {
        let (Some(model), Some(changed)) = (model, last_change(repo, path)) else {
            return Some(Finding::unknown(RULE, "git history cannot be read"));
        };
        if model != 0 && changed > model {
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
