use std::fmt::Write as _;

use super::*;
use crate::order::Ranking;

/// A config of local hooks, each `id` or `id stage,stage`.
fn config(hooks: &[&str]) -> String {
    let mut text = "repos:\n  - repo: local\n    hooks:\n".to_owned();
    for hook in hooks {
        let (id, stages) = hook.split_once(' ').unwrap_or((hook, ""));
        writeln!(text, "      - {{id: {id}, stages: [{stages}]}}").unwrap();
    }
    text
}

fn times(rows: &[(&str, f64, u32)]) -> Times {
    rows.iter()
        .map(|&(hook, s, cores)| {
            let cores = NonZeroU32::new(cores).unwrap();
            (hook.to_owned(), Time { s, cores })
        })
        .collect()
}

struct Ask {
    shards: Option<usize>,
    budget_s: Option<f64>,
    cores: u32,
    locks: &'static [&'static [&'static str]],
}

impl Default for Ask {
    fn default() -> Self {
        Self {
            shards: None,
            budget_s: None,
            cores: 16,
            locks: &[],
        }
    }
}

fn plan(hooks: &[&str], times: &Times, ask: &Ask) -> Plan {
    let text = config(hooks);
    let locks = ask
        .locks
        .iter()
        .enumerate()
        .map(|(at, ids)| {
            (
                at.to_string(),
                ids.iter().map(|&id| id.to_owned()).collect(),
            )
        })
        .collect();
    shard(&Request {
        config: Some(&text),
        files: &[],
        times,
        shards: ask.shards.and_then(NonZeroUsize::new),
        budget_s: ask.budget_s,
        cores: NonZeroU32::new(ask.cores).unwrap(),
        stages: &["pre-commit", "pre-push"],
        runner: Runner::Prek,
        deferred: &[],
        locks: &locks,
        ranking: &Ranking::default(),
    })
    .unwrap()
}

fn hooks(plan: &Plan) -> Vec<Vec<&str>> {
    plan.shards
        .iter()
        .map(|shard| shard.hooks.iter().map(String::as_str).collect())
        .collect()
}

/// The textbook case where the longest-first rule gives 11 and the optimum is 9.
const SEVEN: [&str; 7] = ["a", "b", "c", "d", "e", "f", "g"];

fn seven() -> Times {
    let seconds = [5.0, 5.0, 4.0, 4.0, 3.0, 3.0, 3.0];
    let rows: Vec<(&str, f64, u32)> = SEVEN
        .into_iter()
        .zip(seconds)
        .map(|(id, s)| (id, s, 1))
        .collect();
    times(&rows)
}

#[test]
fn the_longest_go_first_and_a_shard_keeps_config_order() {
    let ask = Ask {
        shards: Some(3),
        ..Ask::default()
    };
    let out = plan(&SEVEN, &seven(), &ask);
    assert_eq!(
        hooks(&out),
        [vec!["a", "e", "g"], vec!["b", "f"], vec!["c", "d"]]
    );
    assert_eq!(out.makespan_s, Some(11.0));
    assert_eq!(out.within_budget, None);
    assert_eq!(
        out.shards[1].command,
        [["prek", "run", "--all-files", "b", "f"]]
    );
}

#[test]
fn a_budget_takes_the_fewest_shards_that_meet_it() {
    let ask = Ask {
        budget_s: Some(15.0),
        ..Ask::default()
    };
    let out = plan(&SEVEN, &seven(), &ask);
    assert_eq!(out.shards.len(), 2);
    assert_eq!(out.within_budget, Some(true));
}

#[test]
fn a_budget_below_the_longest_hook_is_not_met_with_no_useless_shards() {
    let ask = Ask {
        budget_s: Some(1.0),
        ..Ask::default()
    };
    let out = plan(&["a", "b"], &times(&[("a", 9.0, 1), ("b", 2.0, 1)]), &ask);
    assert_eq!(out.shards.len(), 2);
    assert_eq!(out.within_budget, Some(false));
}

#[test]
fn the_cores_cap_the_shards() {
    let measured = times(&[("a", 10.0, 4), ("b", 10.0, 1), ("c", 10.0, 1)]);
    let mut ask = Ask {
        budget_s: Some(10.0),
        cores: 8,
        ..Ask::default()
    };
    let out = plan(&["a", "b", "c"], &measured, &ask);
    assert_eq!((out.shards.len(), out.within_budget), (2, Some(false)));
    // asked shards are kept, but more than the cores hold prove nothing
    ask.shards = Some(3);
    let out = plan(&["a", "b", "c"], &measured, &ask);
    assert_eq!((out.shards.len(), out.within_budget), (3, Some(false)));
    // one hook needs more cores than there are
    ask.cores = 2;
    ask.shards = None;
    ask.budget_s = Some(100.0);
    let out = plan(&["a", "b", "c"], &measured, &ask);
    assert_eq!((out.shards.len(), out.within_budget), (1, Some(false)));
}

#[test]
fn an_unmeasured_hook_counts_as_the_largest_and_proves_no_budget() {
    let ask = Ask {
        budget_s: Some(100.0),
        ..Ask::default()
    };
    // a row of a hook that is not in the config still counts for the largest
    let out = plan(
        &["a", "new"],
        &times(&[("a", 1.0, 1), ("gone", 7.0, 1)]),
        &ask,
    );
    assert_eq!(out.unmeasured, ["new"]);
    assert_eq!(out.makespan_s, Some(8.0));
    assert_eq!(out.within_budget, Some(false));
}

#[test]
fn with_no_time_at_all_the_hooks_are_spread_and_nothing_is_predicted() {
    let ask = Ask {
        budget_s: Some(100.0),
        cores: 2,
        ..Ask::default()
    };
    let out = plan(&["a", "b", "c"], &Times::new(), &ask);
    assert_eq!(hooks(&out), [vec!["a", "c"], vec!["b"]]);
    assert_eq!((out.makespan_s, out.within_budget), (None, Some(false)));
    assert_eq!(out.shards[0].predicted_s, None);
}

#[test]
fn no_hooks_give_no_shards() {
    let ask = Ask {
        budget_s: Some(1.0),
        shards: Some(4),
        ..Ask::default()
    };
    let out = plan(&["a manual"], &Times::new(), &ask);
    assert_eq!(out.shards.len(), 0);
    assert_eq!((out.makespan_s, out.within_budget), (Some(0.0), Some(true)));
}

#[test]
fn a_huge_number_of_shards_is_one_per_hook() {
    let ask = Ask {
        shards: Some(usize::MAX),
        ..Ask::default()
    };
    assert_eq!(plan(&SEVEN, &seven(), &ask).shards.len(), 7);
}

#[test]
fn each_stage_of_an_id_is_called_and_counted() {
    let ask = Ask {
        shards: Some(1),
        ..Ask::default()
    };
    let out = plan(
        &["a pre-commit", "a pre-push", "b pre-push"],
        &times(&[("a", 3.0, 1), ("b", 1.0, 1)]),
        &ask,
    );
    assert_eq!(out.makespan_s, Some(7.0));
    assert_eq!(
        out.shards[0].command,
        [
            vec!["prek", "run", "--all-files", "a"],
            vec![
                "prek",
                "run",
                "--all-files",
                "--hook-stage",
                "pre-push",
                "a",
                "b"
            ],
        ]
    );
}

#[test]
fn of_several_rows_the_largest_counts() {
    let text =
        "{\"hook\":\"a\",\"s\":2,\"cores\":4}\n\n{\"hook\":\"a\",\"s\":3.5,\"lock\":\"x\"}\n";
    assert_eq!(read_times(text).unwrap(), times(&[("a", 3.5, 4)]));
}

#[test]
fn a_line_that_is_no_row_is_refused_by_its_number() {
    for line in [
        "nonsense",
        r#"{"hook":"a"}"#,
        r#"{"s":1}"#,
        r#"{"hook":"a","s":-1}"#,
        r#"{"hook":"a","s":NaN}"#,
        r#"{"hook":"a","s":null}"#,
        r#"{"hook":"a","s":1e10}"#,
        r#"{"hook":"a","s":1e999}"#,
        r#"{"hook":"a","s":1,"cores":0}"#,
        r#"{"hook":"a","s":1,"cores":1.5}"#,
        r#"{"hook":"a","s":1,"s":2}"#,
    ] {
        let why = read_times(&format!("{{\"hook\":\"ok\",\"s\":1}}\n{line}\n")).unwrap_err();
        assert!(why.starts_with("line 2:"), "{line}: {why}");
    }
}

#[test]
fn a_lock_group_goes_to_one_shard_and_overlapping_groups_join() {
    let measured = times(&[("a", 3.0, 1), ("b", 3.0, 1), ("c", 3.0, 1), ("d", 1.0, 1)]);
    let ask = Ask {
        shards: Some(3),
        locks: &[&["c", "a"], &["d", "c"]],
        ..Ask::default()
    };
    let locked = plan(&["a", "b", "c", "d"], &measured, &ask);
    assert_eq!(hooks(&locked), [vec!["a", "c", "d"], vec!["b"]]);
    assert_eq!(locked.makespan_s, Some(7.0));
}

#[test]
fn a_config_that_does_not_name_every_hook_is_refused() {
    let good = config(&["a"]);
    let odd = config(&["x:y"]);
    for (text, files) in [
        (None, vec![]),
        (Some("repos: 1"), vec![]),
        (Some(good.as_str()), vec!["sub/.pre-commit-config.yaml"]),
        (Some(good.as_str()), vec!["prek.toml"]),
        (Some(odd.as_str()), vec![]),
    ] {
        let files: Vec<String> = files.into_iter().map(str::to_owned).collect();
        let refused = shard(&Request {
            config: text,
            files: &files,
            times: &Times::new(),
            shards: NonZeroUsize::new(1),
            budget_s: None,
            cores: NonZeroU32::MIN,
            stages: &["pre-commit"],
            runner: Runner::Prek,
            deferred: &[],
            locks: &BTreeMap::new(),
            ranking: &Ranking::default(),
        });
        assert!(refused.is_err(), "{text:?} {files:?}");
    }
}
