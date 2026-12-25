//! `stats`: how fast work lands and ships, from git tags and an optional ship log.
//!
//! The ship log is JSON lines, one per landing attempt: `ts` (ISO 8601, the attempt's end) and `repo` are
//! required; `branch`, `shipped`, `total_s`, `lander_s`, `gate_s`, `failed_stage`, `gated_twice` and `tree`
//! are read when present. Other fields and broken lines are ignored. A number that needs a field which one
//! attempt of the repo lacks is `n/a`, never 0.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde_json::Value;

use crate::text::printable;
use crate::time::{DAY, day_of, timestamp};

/// One attempt counts at most this many seconds in the lane time.
const LANE_CAP_S: f64 = 3600.0;
/// Failures the shared lane causes; the others are the branch's own.
const CONGESTION_STAGES: [&str; 3] = ["merge", "land", "held"];

/// One attempt to land a branch.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The attempt's end, epoch seconds.
    pub ts: i64,
    /// The repo.
    pub repo: String,
    branch: Option<String>,
    shipped: Option<bool>,
    total_s: Option<f64>,
    lander_s: Option<f64>,
    gate_s: Option<f64>,
    failed_stage: Option<String>,
    gated_twice: Option<bool>,
    tree: Option<String>,
}

/// The readable rows of a ship log; a broken line or one without `ts` and `repo` is skipped.
#[must_use]
pub fn parse_rows(text: &str) -> Vec<Row> {
    // A negative duration is as unusable as a missing one.
    let seconds = |value: &Value| value.as_f64().filter(|s| *s >= 0.0);
    let word = |value: &Value| value.as_str().filter(|w| !w.is_empty()).map(str::to_owned);
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|row| {
            Some(Row {
                ts: row["ts"].as_str().and_then(timestamp)?,
                repo: row["repo"].as_str()?.to_owned(),
                branch: word(&row["branch"]),
                shipped: row["shipped"].as_bool(),
                total_s: seconds(&row["total_s"]),
                lander_s: seconds(&row["lander_s"]),
                gate_s: seconds(&row["gate_s"]),
                failed_stage: word(&row["failed_stage"]),
                gated_twice: row["gated_twice"].as_bool(),
                tree: word(&row["tree"]),
            })
        })
        .collect()
}

/// `{tree: commit time of the branch tip}` from `git log --format=%H %T %ct %P`, newest first: a merge commit
/// holds the landed tree and its second parent is the tip; another commit is its own tip.
#[must_use]
pub fn tree_tips(log: &str) -> Tips {
    let commits: Vec<Commit<'_>> = log.lines().filter_map(commit).collect();
    let times: HashMap<&str, i64> = commits.iter().map(|c| (c.hash, c.time)).collect();
    // Newest first, so the earliest landing of a tree is written last and wins.
    commits
        .iter()
        .map(|c| {
            let tip = c.second_parent.and_then(|p| times.get(p));
            (c.tree.to_owned(), *tip.unwrap_or(&c.time))
        })
        .collect()
}

/// `{tree: commit time of the branch tip}`.
pub type Tips = HashMap<String, i64>;

struct Commit<'a> {
    hash: &'a str,
    tree: &'a str,
    time: i64,
    second_parent: Option<&'a str>,
}

fn commit(line: &str) -> Option<Commit<'_>> {
    let mut words = line.split_whitespace();
    Some(Commit {
        hash: words.next()?,
        tree: words.next()?,
        time: words.next()?.parse().ok()?,
        second_parent: words.nth(1),
    })
}

/// The numbers of one repo; `None` where the data is missing, never 0.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepoStats {
    /// The repo.
    pub repo: String,
    /// Attempts to land.
    pub attempts: usize,
    /// Attempts that landed.
    pub landed: Option<usize>,
    /// Failed attempts, in percent.
    pub failed_pct: Option<usize>,
    /// Median minutes from a branch's first attempt to its landing.
    pub med_min: Option<f64>,
    /// p90 of the same.
    pub p90_min: Option<f64>,
    /// Lane minutes per landed branch.
    pub s_min: Option<f64>,
    /// Attempts that waited for the lane, in percent.
    pub waited_pct: Option<usize>,
    /// Median minutes of those waits.
    pub wait_med_min: Option<f64>,
    /// p90 of the same.
    pub wait_p90_min: Option<f64>,
    /// Failures at `merge`, `land` or `held`.
    pub congestion_fails: Option<usize>,
    /// The other failures.
    pub own_fails: Option<usize>,
    /// Median minutes from the branch's last commit to its landing.
    pub tip_p50_min: Option<f64>,
    /// p90 of the same.
    pub tip_p90_min: Option<f64>,
    /// Attempts held back because the main branch was red.
    pub held: Option<usize>,
    /// Attempts that ran the gate twice, in percent.
    pub twice_pct: Option<usize>,
}

/// One `failed_stage` over all repos.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageStats {
    /// The stage that failed.
    pub failed_stage: String,
    /// Attempts that failed there.
    pub count: usize,
    /// Median gate minutes of those that say.
    pub gate_med_min: Option<f64>,
}

/// The median, `None` for no values.
fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let high = *sorted.get(sorted.len() / 2)?;
    let low = *sorted.get(sorted.len().saturating_sub(1) / 2)?;
    Some(f64::midpoint(low, high))
}

/// The nearest-rank p90, ties rounded to even; `None` for no values.
fn p90(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let scaled = sorted.len() * 9 + 5;
    let (whole, rest) = (scaled / 10, scaled % 10);
    let rank = whole + usize::from(rest > 5 || (rest == 5 && whole % 2 == 1));
    sorted
        .get(rank.saturating_sub(1).min(sorted.len().saturating_sub(1)))
        .copied()
}

fn percent(part: usize, whole: usize) -> usize {
    100 * part / whole.max(1)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "seconds and counts of a log are far below 2^52"
)]
fn minutes(seconds: i64) -> f64 {
    seconds as f64 / 60.0
}

/// Per landing, the minutes from the start of the first attempt since the branch last landed. `None` when an
/// attempt lacks what this needs.
fn minutes_to_landed(rows: &[&Row]) -> Option<Vec<f64>> {
    let mut sorted = rows.to_vec();
    sorted.sort_by_key(|row| row.ts);
    let mut first: BTreeMap<&str, f64> = BTreeMap::new();
    let mut out = Vec::new();
    for row in sorted {
        let branch = row.branch.as_deref()?;
        let start = minutes(row.ts) - row.total_s? / 60.0;
        let first_start = *first.entry(branch).or_insert(start);
        if row.shipped? {
            out.push(minutes(row.ts) - first_start);
            first.remove(branch);
        }
    }
    Some(out)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a count of landings is far below 2^52"
)]
fn repo_stats(repo: &str, rows: &[&Row], tips: &Tips) -> RepoStats {
    // A number that needs a field some attempt lacks is not computed: a part of the log is not the log.
    let attempts = rows.len();
    let shipped: Option<Vec<bool>> = rows.iter().map(|r| r.shipped).collect();
    let landed = shipped.map(|all| all.into_iter().filter(|s| *s).count());
    let times = minutes_to_landed(rows).unwrap_or_default();
    let waits: Option<Vec<f64>> = rows.iter().map(|r| Some(r.lander_s? / 60.0)).collect();
    let waits: Option<Vec<f64>> = waits.map(|all| all.into_iter().filter(|m| *m > 0.0).collect());
    let tipped: Option<Vec<f64>> = landed.and_then(|_| {
        let landings = rows.iter().filter(|r| r.shipped == Some(true));
        // A tree that is not in the history says nothing; a row without one hides a landing.
        let times: Option<Vec<Option<f64>>> = landings
            .map(|r| Some(tips.get(r.tree.as_deref()?).map(|tip| minutes(r.ts - tip))))
            .collect();
        times.map(|all| all.into_iter().flatten().filter(|m| *m >= 0.0).collect())
    });
    // The stage of every failure; `None` when one is not told.
    let stages: Option<Vec<&str>> = landed.and_then(|_| {
        rows.iter()
            .filter(|r| r.shipped == Some(false))
            .map(|r| r.failed_stage.as_deref())
            .collect()
    });
    let count = |wanted: &[&str]| {
        stages
            .as_ref()
            .map(|all| all.iter().filter(|s| wanted.contains(s)).count())
    };
    let congestion = count(&CONGESTION_STAGES);
    let lane: Option<f64> = rows
        .iter()
        .map(|r| Some(r.total_s?.min(LANE_CAP_S)))
        .sum::<Option<f64>>();
    let twice: Option<Vec<bool>> = rows.iter().map(|r| r.gated_twice).collect();
    let wait_minutes = waits.as_deref().unwrap_or_default();
    let tip_minutes = tipped.as_deref().unwrap_or_default();
    RepoStats {
        repo: repo.to_owned(),
        attempts,
        landed,
        failed_pct: landed.map(|landed| percent(attempts - landed, attempts)),
        med_min: median(&times),
        p90_min: p90(&times),
        s_min: landed
            .filter(|landed| *landed > 0)
            .zip(lane)
            .map(|(landed, lane)| lane / 60.0 / landed as f64),
        waited_pct: waits.as_ref().map(|w| percent(w.len(), attempts)),
        wait_med_min: median(wait_minutes),
        wait_p90_min: p90(wait_minutes),
        congestion_fails: congestion,
        own_fails: stages
            .as_ref()
            .zip(congestion)
            .map(|(all, congestion)| all.len() - congestion),
        tip_p50_min: median(tip_minutes),
        tip_p90_min: p90(tip_minutes),
        held: count(&["held"]),
        twice_pct: twice.map(|all| percent(all.into_iter().filter(|t| *t).count(), attempts)),
    }
}

/// The numbers per repo, by repo name.
#[must_use]
pub fn per_repo(rows: &[Row], tips: &Tips) -> Vec<RepoStats> {
    let mut repos: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows {
        repos.entry(&row.repo).or_default().push(row);
    }
    repos
        .iter()
        .map(|(repo, rows)| repo_stats(repo, rows, tips))
        .collect()
}

/// Count and median gate minutes per `failed_stage`, the most frequent first.
#[must_use]
pub fn per_stage(rows: &[Row]) -> Vec<StageStats> {
    let mut stages: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows {
        // A failure that names no stage is still a failure.
        let stage = match (&row.failed_stage, row.shipped) {
            (Some(stage), _) => stage.as_str(),
            (None, Some(false)) => "n/a",
            _ => continue,
        };
        stages.entry(stage).or_default().push(row);
    }
    let mut out: Vec<StageStats> = stages
        .iter()
        .map(|(stage, rows)| StageStats {
            failed_stage: (*stage).to_owned(),
            count: rows.len(),
            gate_med_min: median(
                &rows
                    .iter()
                    .filter_map(|r| r.gate_s.map(|s| s / 60.0))
                    .collect::<Vec<_>>(),
            ),
        })
        .collect();
    out.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then(a.failed_stage.cmp(&b.failed_stage))
    });
    out
}

/// The tags of one kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagStats {
    /// `v*` (releases) or `deploy-*` (deployments).
    pub tags: &'static str,
    /// How many.
    pub count: usize,
    /// How many a week, from the first one (or `--since`) to now.
    pub per_week: Option<f64>,
    /// The day of the last one.
    pub last: Option<String>,
}

/// A tag pattern and the test of a name against it.
type Kind<'a> = (&'static str, &'a dyn Fn(&str) -> bool);

/// Releases and deployments from `git for-each-ref --format=%(refname:short) %(creatordate:unix) refs/tags`.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "counts and days of a tag list are far below 2^52"
)]
pub fn tag_stats(refs: &str, since: Option<i64>, now: i64) -> Vec<TagStats> {
    let tags: Vec<(&str, i64)> = refs
        .lines()
        .filter_map(|line| {
            let (name, time) = line.rsplit_once(' ')?;
            Some((name, time.parse().ok()?))
        })
        .filter(|(_, time)| since.is_none_or(|since| *time >= since))
        .collect();
    let release = |name: &str| {
        name.strip_prefix('v')
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    let deploy = |name: &str| name.starts_with("deploy-");
    let kinds: [Kind<'_>; 2] = [("v*", &release), ("deploy-*", &deploy)];
    kinds
        .into_iter()
        .map(|(kind, is)| {
            let times: Vec<i64> = tags.iter().filter(|t| is(t.0)).map(|t| t.1).collect();
            let from = since.or_else(|| times.iter().min().copied());
            let weeks = from.map(|from| ((now - from) as f64 / (7 * DAY) as f64).max(1.0));
            TagStats {
                tags: kind,
                count: times.len(),
                per_week: weeks
                    .filter(|_| !times.is_empty())
                    .map(|weeks| times.len() as f64 / weeks),
                last: times.iter().max().map(|&time| day_of(time)),
            }
        })
        .collect()
}

fn cell(value: Option<f64>, width: usize) -> String {
    value.map_or_else(
        || format!("{:>width$}", "n/a"),
        |value| format!("{value:width$.1}"),
    )
}

fn number(value: Option<usize>, width: usize) -> String {
    value.map_or_else(
        || format!("{:>width$}", "n/a"),
        |value| format!("{value:width$}"),
    )
}

fn share(value: Option<usize>, width: usize) -> String {
    value.map_or_else(
        || format!("{:>width$}", "n/a", width = width + 1),
        |value| format!("{value:width$}%"),
    )
}

/// The report as text lines: the tags, then (with a log) the table per repo and the failed stages.
#[must_use]
pub fn text(tags: &[TagStats], repos: Option<&[RepoStats]>, stages: &[StageStats]) -> Vec<String> {
    let mut out = vec![format!(
        "{:10} {:>6} {:>6} {:>10}",
        "tags", "count", "/week", "last"
    )];
    out.extend(tags.iter().map(|t| {
        format!(
            "{:10} {:6} {} {:>10}",
            t.tags,
            t.count,
            cell(t.per_week, 6),
            t.last.as_deref().unwrap_or("n/a")
        )
    }));
    let Some(repos) = repos else {
        return out;
    };
    out.push(String::new());
    if repos.is_empty() {
        out.push("no ship rows in range".to_owned());
        return out;
    }
    out.push(format!(
        "{:22} {:>4} {:>5} {:>5} {:>6} {:>6} {:>5} {:>5} {:>5} {:>5} {:>4} {:>4} {:>6} {:>6} {:>4} {:>5}",
        "repo", "att", "land", "fail", "med m", "p90 m", "S m", "wait%", "w med", "w p90", "cong", "own", "tip50",
        "tip90", "held", "twice"
    ));
    out.extend(repos.iter().map(|s| {
        format!(
            "{:22} {:4} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            printable(&s.repo),
            s.attempts,
            number(s.landed, 5),
            share(s.failed_pct, 4),
            cell(s.med_min, 6),
            cell(s.p90_min, 6),
            cell(s.s_min, 5),
            share(s.waited_pct, 4),
            cell(s.wait_med_min, 5),
            cell(s.wait_p90_min, 5),
            number(s.congestion_fails, 4),
            number(s.own_fails, 4),
            cell(s.tip_p50_min, 6),
            cell(s.tip_p90_min, 6),
            number(s.held, 4),
            share(s.twice_pct, 4)
        )
    }));
    if !stages.is_empty() {
        out.push(String::new());
        out.push(format!(
            "{:22} {:>5} {:>10}",
            "failed_stage", "count", "gate med m"
        ));
        out.extend(stages.iter().map(|s| {
            format!(
                "{:22} {:5} {}",
                printable(&s.failed_stage),
                s.count,
                cell(s.gate_med_min, 10)
            )
        }));
    }
    out.push(String::new());
    out.extend(
        [
            "med/p90 m: first attempt to landed. S m: lane minutes per landed branch (each attempt capped at 60 min).",
            "wait%, w med, w p90: share of attempts that waited for the lane, median and p90 minutes of those.",
            "cong: failed at merge, land or held; own: other failures. tip50/tip90: last commit to landed.",
            "held: attempts refused because the main branch was red. twice: attempts that ran the gate twice.",
        ]
        .map(str::to_owned),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = r#"
{"ts":"2030-01-01T10:00:00Z","repo":"app","branch":"a","shipped":false,"total_s":120,"lander_s":0,"failed_stage":"gate","gate_s":60,"gated_twice":false}
{"ts":"2030-01-01T10:10:00Z","repo":"app","branch":"a","shipped":true,"total_s":300,"lander_s":60,"tree":"t1","gated_twice":false}
{"ts":"2030-01-01T11:00:00Z","repo":"app","branch":"b","shipped":false,"total_s":7200,"lander_s":0,"failed_stage":"held","gated_twice":true}
not json
{"repo":"app"}
"#;

    fn row(ts: &str, rest: &str) -> String {
        format!("{{\"ts\":\"{ts}\",\"repo\":\"app\"{rest}}}\n")
    }

    #[test]
    fn a_reused_branch_name_keeps_each_landing() {
        let landing = r#","branch":"a","shipped":true,"total_s":60"#;
        let log = [1, 2, 3]
            .map(|day| row(&format!("2030-01-0{day}T10:00:00Z"), landing))
            .concat();
        let found = per_repo(&parse_rows(&log), &Tips::new());
        assert_eq!((found[0].med_min, found[0].p90_min), (Some(1.0), Some(1.0)));
    }

    #[test]
    fn p90_of_ten_values_is_the_ninth() {
        let log = (1..=10)
            .map(|n| {
                let rest = format!(r#","branch":"b{n}","shipped":true,"total_s":{}"#, n * 60);
                row(&format!("2030-01-{n:02}T10:00:00Z"), &rest)
            })
            .collect::<String>();
        let found = per_repo(&parse_rows(&log), &Tips::new());
        assert_eq!(found[0].p90_min, Some(9.0));
    }

    #[test]
    fn a_missing_field_gives_no_number() {
        // Two attempts without a branch are not one branch; a negative duration is no duration.
        let log = [
            row("2030-01-01T10:00:00Z", r#","shipped":false,"total_s":60"#),
            row("2030-01-01T11:00:00Z", r#","shipped":true,"total_s":-5"#),
        ]
        .concat();
        let rows = parse_rows(&log);
        let found = per_repo(&rows, &Tips::new());
        let app = &found[0];
        assert_eq!(
            (app.med_min, app.s_min, app.tip_p50_min),
            (None, None, None)
        );
        assert_eq!(
            (app.waited_pct, app.twice_pct, app.held),
            (None, None, None)
        );
        assert_eq!(per_stage(&rows)[0].failed_stage, "n/a");
    }

    #[test]
    fn a_log_gives_the_numbers_of_a_repo() {
        let rows = parse_rows(LOG);
        assert_eq!(rows.len(), 3);
        let tips = HashMap::from([("t1".to_owned(), timestamp("2030-01-01T10:00:00Z").unwrap())]);
        let found = per_repo(&rows, &tips);
        let app = &found[0];
        assert_eq!(
            (app.attempts, app.landed, app.failed_pct),
            (3, Some(1), Some(66))
        );
        // From the first attempt's start (09:58) to the landing (10:10).
        assert_eq!(app.med_min, Some(12.0));
        // 120 + 300 + 3600 (capped) seconds over one landing.
        assert_eq!(app.s_min, Some(67.0));
        assert_eq!((app.waited_pct, app.wait_med_min), (Some(33), Some(1.0)));
        assert_eq!(
            (app.congestion_fails, app.own_fails, app.held),
            (Some(1), Some(1), Some(1))
        );
        assert_eq!((app.tip_p50_min, app.twice_pct), (Some(10.0), Some(33)));
        let stages = per_stage(&rows);
        assert_eq!(stages[0].failed_stage, "gate");
        assert_eq!(stages[0].gate_med_min, Some(1.0));
    }

    #[test]
    fn a_merge_commit_names_the_tip() {
        let tips = tree_tips("m T 30 a b\nb T 20 a\na S 10\n");
        assert_eq!(tips["T"], 20);
        assert_eq!(tips["S"], 10);
    }

    #[test]
    fn tags_are_counted_by_kind() {
        let found = tag_stats("v1.0.0 0\nvery 0\ndeploy-1 604800\n", None, 14 * DAY);
        assert_eq!((found[0].count, found[0].per_week), (1, Some(0.5)));
        assert_eq!((found[1].count, found[1].per_week), (1, Some(1.0)));
        assert_eq!(found[1].last.as_deref(), Some("1970-01-08"));
        assert_eq!(tag_stats("", None, DAY)[0].per_week, None);
    }
}
