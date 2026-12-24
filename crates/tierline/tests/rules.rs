//! The catalogue of `check`: its examples run, `rules` and `explain` show it, and a skipped or not-run rule is
//! seen in the output.

#![cfg(unix)]
#![expect(
    clippy::unwrap_used,
    reason = "a fixture that cannot be read fails its test"
)]

mod common;

use common::{Fixture, lines};
use serde_json::Value;
use tierline_core::check::{CATALOGUE, Example};

/// The findings of one rule for an example.
fn findings(example: &Example, rule: &str) -> Vec<Value> {
    let repo = Fixture::empty();
    for &(path, text) in example.files {
        repo.write(path, text);
    }
    repo.commit("example", "2030-01-01T00:00:00Z");
    let done = repo.run(&[&["check", "--json"][..], example.args].concat());
    lines(&done.stdout)
        .iter()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|finding| finding["rule"] == rule)
        .collect()
}

#[test]
fn every_bad_example_raises_its_rule_and_every_good_one_does_not() {
    for rule in &CATALOGUE {
        let bad = findings(&rule.bad, rule.short());
        assert!(
            bad.iter()
                .any(|f| f["state"] == "fail" && f.get("suppression").is_none()),
            "{}: bad example: {bad:#?}",
            rule.id
        );
        let good = findings(&rule.good, rule.short());
        assert!(
            !good.is_empty() && good.iter().all(|f| f["state"] == "ok"),
            "{}: good example: {good:#?}",
            rule.id
        );
    }
}

#[test]
fn a_skipped_and_a_not_run_rule_are_counted_with_their_reasons() {
    let repo = Fixture::good();
    repo.write(
        "dev-flow.toml",
        &format!(
            "{}[check]\nskip = [{{ rule = \"pins-fresh\", reason = \"pinned on purpose\" }}]\n",
            common::FLOW
        ),
    );
    let done = repo.run(&["check", "--latest", "0.2.0"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let err = String::from_utf8_lossy(&done.stderr);
    for wanted in [
        "skipped (dev-flow.toml [check] skip) dev-flow pins-fresh: fail: behind: minor:",
        "[reason: pinned on purpose]",
        "not run dev-flow changelog: the entry of a change (no --base)",
        "unknown dev-flow ci: the required check names were not read",
        "dev-flow: 11 rules: 0 failed, 1 skipped, 1 not run, 1 unknown",
    ] {
        assert!(err.contains(wanted), "no {wanted:?} in {err}");
    }
}

#[test]
fn a_skip_without_a_reason_does_not_apply_and_a_stale_one_fails() {
    let repo = Fixture::good();
    let done = repo.run(&["check", "--latest", "0.2.0", "--skip", "pins-fresh"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(out.contains("dev-flow pins-fresh: behind: minor:"), "{out}");
    assert!(
        out.contains("dev-flow skip-no-reason: --skip of `pins-fresh` gives no reason"),
        "{out}"
    );

    let done = repo.run(&["check", "--skip", "agents=nothing to skip"]);
    assert_eq!(done.status.code(), Some(1), "{done:?}");
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(
        out.contains("dev-flow skip-unused: --skip of `agents` skips nothing"),
        "{out}"
    );

    let done = repo.run(&[
        "check",
        "--skip",
        "agents=nothing to skip",
        "--skip",
        "dev-flow-skip-unused=kept for the next move",
    ]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
}

#[test]
fn rules_and_explain_read_the_catalogue() {
    let repo = Fixture::good();
    repo.write(
        "dev-flow.toml",
        &format!(
            "{}[check]\nskip = [\"agents\", {{ rule = \"ci\", reason = \"no CI yet\" }}]\n",
            common::FLOW
        ),
    );
    let done = repo.run(&["rules"]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let out = lines(&done.stdout);
    assert_eq!(out.len(), CATALOGUE.len(), "{out:#?}");
    assert_eq!(out[0], "dev-flow-agents  on  repo kind named");
    assert!(
        out.iter()
            .any(|l| l.starts_with("dev-flow-ci  off (dev-flow.toml [check] skip: no CI yet)")),
        "{out:#?}"
    );

    for rule in &CATALOGUE {
        let done = repo.run(&["explain", rule.short(), "--json"]);
        let entry: Value = serde_json::from_slice(&done.stdout).unwrap();
        assert_eq!(entry["id"], rule.id);
        for key in [
            "name", "what", "why", "bad", "good", "fix", "weight", "basis", "since", "options",
        ] {
            assert!(!entry[key].is_null(), "{}: {key}", rule.id);
        }
    }
    let done = repo.run(&["explain", "dev-flow-tiers"]);
    let out = String::from_utf8_lossy(&done.stdout);
    for wanted in ["what: ", "why: ", "fix: ", "\nbad:\n", "\ngood:\n"] {
        assert!(out.contains(wanted), "{out}");
    }
    assert_eq!(repo.run(&["explain", "bogus"]).status.code(), Some(2));
}

#[test]
fn the_rules_table_of_the_setup_page_is_the_catalogue() {
    let page =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference/setup.md");
    let page = std::fs::read_to_string(page).unwrap();
    let rows: String = CATALOGUE
        .iter()
        .map(|rule| format!("| `{}` | {} |\n", rule.short(), rule.what))
        .collect::<Vec<_>>()
        .concat();
    let table = format!("| Rule of `check` | What it finds |\n| --- | --- |\n{rows}\n");
    assert!(
        page.contains(&table),
        "docs/reference/setup.md needs:\n{table}"
    );
}
