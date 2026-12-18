//! `shard` on a real checkout.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be built fails its test"
)]

mod common;

use common::{Fixture, lines};
use serde_json::{Value, json};

const CONFIG: &str = "\
repos:
  - repo: local
    hooks:
      - {id: gen, name: g, language: system, entry: x}
      - {id: slow, name: s, language: system, entry: x}
      - {id: check, name: c, language: system, entry: x}
      - {id: push, name: p, language: system, entry: x, stages: [pre-push]}
      - {id: hand, name: h, language: system, entry: x, stages: [manual]}
";

const TIMES: &str = "\
{\"hook\":\"gen\",\"s\":10,\"cores\":1}
{\"hook\":\"slow\",\"s\":100,\"cores\":2}
{\"hook\":\"check\",\"s\":50,\"cores\":1}
{\"hook\":\"push\",\"s\":30,\"cores\":1}
";

fn repo() -> Fixture {
    let repo = Fixture::empty();
    repo.write(".pre-commit-config.yaml", CONFIG);
    repo.write("times.jsonl", TIMES);
    repo
}

fn shard(repo: &Fixture, more: &[&str]) -> Value {
    let args = [&["shard", "--times", "times.jsonl"], more].concat();
    let done = repo.run(&args);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let out = lines(&done.stdout);
    assert_eq!(out.len(), 1);
    serde_json::from_str(&out[0]).unwrap()
}

#[test]
fn a_budget_gives_shards_and_the_commands_that_run_them() {
    let repo = repo();
    let answer = shard(&repo, &["--budget", "100", "--cores", "8"]);
    assert_eq!(
        answer,
        json!({
            "schema_version": 1, "budget_s": 100.0, "cores": 8, "makespan_s": 100.0,
            "within_budget": true, "unmeasured": [],
            "shards": [
                {"hooks": ["slow"], "predicted_s": 100.0,
                 "command": [["prek", "run", "--all-files", "slow"]]},
                {"hooks": ["gen", "check", "push"], "predicted_s": 90.0,
                 "command": [["prek", "run", "--all-files", "gen", "check"],
                             ["prek", "run", "--all-files", "--hook-stage", "pre-push", "push"]]},
            ],
        })
    );
}

#[test]
fn the_skipped_hooks_of_select_are_left_out() {
    let repo = repo();
    let answer = shard(
        &repo,
        &[
            "--shards",
            "1",
            "--cores",
            "2",
            "--deferred",
            "slow",
            "push",
        ],
    );
    assert_eq!(answer["shards"][0]["hooks"], json!(["gen", "check"]));
    assert_eq!(answer["within_budget"], Value::Null);
    // a full run of `select` skips nothing and gives an empty list
    let answer = shard(&repo, &["--shards", "1", "--cores", "2", "--deferred"]);
    assert_eq!(
        answer["shards"][0]["hooks"],
        json!(["gen", "slow", "check", "push"])
    );
}

#[test]
fn what_cannot_be_read_exits_2() {
    let repo = repo();
    let base = ["shard", "--times", "times.jsonl", "--cores", "2"];
    for more in [
        &[][..],
        &["--shards", "0"],
        &["--budget", "0"],
        &["--budget", "NaN"],
        &["--budget", "inf"],
    ] {
        let done = repo.run(&[&base[..], more].concat());
        assert_eq!(done.status.code(), Some(2), "{more:?}");
    }
    repo.write("times.jsonl", "{\"hook\":\"gen\",\"s\":1}\nnonsense\n");
    let done = repo.run(&[&base[..], &["--shards", "1"]].concat());
    assert_eq!(done.status.code(), Some(2));
    assert!(lines(&done.stderr)[0].contains("times.jsonl: line 2:"));
    std::fs::remove_file(repo.root().join("times.jsonl")).unwrap();
    let done = repo.run(&[&base[..], &["--shards", "1"]].concat());
    assert_eq!(done.status.code(), Some(2));
}

#[test]
fn a_lock_of_dev_flow_toml_keeps_hooks_in_one_shard() {
    let repo = repo();
    repo.write(
        "dev-flow.toml",
        "kind = \"tool\"\n[run.locks]\ncargo = [\"slow\", \"gen\"]\n",
    );
    let answer = shard(&repo, &["--shards", "3", "--cores", "8"]);
    let together = answer["shards"].as_array().unwrap().iter().any(|shard| {
        let hooks = shard["hooks"].as_array().unwrap();
        hooks.contains(&json!("gen")) && hooks.contains(&json!("slow"))
    });
    assert!(together, "{answer}");
}
