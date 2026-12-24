//! `tierline check --format ommascore`: one `OmmaScore` `check-result/1` record per rule.

#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a line that is not JSON fails its test")]

mod common;

use common::{Fixture, lines};
use serde_json::{Value, json};

const RULES: [&str; 11] = [
    "agents",
    "tiers",
    "release",
    "changelog",
    "diagram",
    "ci",
    "no-vendored",
    "wiring",
    "pins-fresh",
    "skip-no-reason",
    "skip-unused",
];

fn records(repo: &Fixture, extra: &[&str]) -> (Vec<Value>, i32) {
    let mut args = vec!["check", "--format", "ommascore", "--required", "dev-flow"];
    args.extend_from_slice(extra);
    let done = repo.run(&args);
    let found = lines(&done.stdout)
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (found, done.status.code().unwrap())
}

fn outcome<'a>(found: &'a [Value], rule: &str) -> &'a Value {
    let check = format!("dev-flow-{rule}");
    found
        .iter()
        .find(|record| record["check"] == check)
        .unwrap()
}

#[test]
fn a_good_repo_gives_one_passing_record_per_rule() {
    let repo = Fixture::good();
    let extra = ["--base", "HEAD", "--subject", "me/app", "--latest", "0.1.0"];
    let (found, code) = records(&repo, &extra);
    assert_eq!(code, 0);
    assert_eq!(found.len(), RULES.len(), "{found:#?}");
    for (record, rule) in found.iter().zip(RULES) {
        assert_eq!(record["check"], format!("dev-flow-{rule}"));
        assert_eq!(record["subject"], "me/app");
        assert_eq!(record["outcome"], "pass", "{record}");
        assert_eq!(record["weight"], 50);
        assert_eq!(record["confidence"], 100);
        assert!(
            record["checker"].as_str().unwrap().starts_with("tierline "),
            "{record}"
        );
    }
}

#[test]
fn a_broken_rule_is_one_failing_record_and_the_exit_code_of_check() {
    let repo = Fixture::good();
    // Two findings of the same rule, one record.
    repo.replace("AGENTS.md", "`just smoke`", "`just verify`");
    repo.replace("AGENTS.md", "`just q-check`", "none");
    let (found, code) = records(&repo, &[]);
    assert_eq!(code, 1);
    assert_eq!(found.len(), RULES.len(), "{found:#?}");
    let tiers = outcome(&found, "tiers");
    assert_eq!(tiers["outcome"], "fail");
    let evidence = tiers["evidence"].as_str().unwrap();
    assert!(
        evidence.contains("T2") && evidence.contains("T3"),
        "{evidence}"
    );

    let (warned, code) = records(&repo, &["--warn"]);
    assert_eq!(
        (outcome(&warned, "tiers")["outcome"].clone(), code),
        (json!("fail"), 0)
    );
}

#[test]
fn what_cannot_be_read_is_unknown_never_a_pass() {
    let repo = Fixture::good();
    std::fs::remove_file(repo.root().join(".git/../../atlas")).unwrap();
    let (found, code) = records(&repo, &[]);
    assert_eq!(code, 0);
    assert_eq!(
        outcome(&found, "diagram")["outcome"],
        "unknown",
        "{found:#?}"
    );
}

#[test]
fn the_subject_is_the_owner_and_name_of_origin_or_the_folder() {
    let repo = Fixture::good();
    let (found, _) = records(&repo, &[]);
    assert_eq!(found[0]["subject"], "repo");
    for url in [
        "https://github.com/me/app.git",
        "git@github.com:me/app.git",
        "ssh://git@github.com/me/app",
        "https://github.com/me/app/",
    ] {
        repo.git(&["config", "remote.origin.url", url]);
        let (found, _) = records(&repo, &[]);
        assert_eq!(found[0]["subject"], "me/app", "{url}");
    }
    // A local path as origin names no owner.
    repo.git(&["config", "remote.origin.url", "/srv/git/app.git"]);
    let (found, _) = records(&repo, &[]);
    assert_eq!(found[0]["subject"], "repo");
}

#[test]
fn the_two_machine_formats_do_not_mix_and_subject_needs_records() {
    let repo = Fixture::good();
    for args in [
        ["check", "--json", "--format", "ommascore"].as_slice(),
        ["check", "--subject", "me/app"].as_slice(),
    ] {
        assert_eq!(repo.run(args).status.code(), Some(2), "{args:?}");
    }
    let blank = repo.run(&["check", "--format", "ommascore", "--subject", " "]);
    assert_eq!(blank.status.code(), Some(2));
    assert_eq!(String::from_utf8_lossy(&blank.stdout), "");
}
