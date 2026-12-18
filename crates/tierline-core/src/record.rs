//! `tier-record/1`: one line per run of a tier, and what such lines prove about a tree.
//!
//! Whatever does not clearly show a pass counts as no proof.

use serde::{Deserialize, Serialize};

use crate::time::timestamp;

/// The `schema` of a record.
pub const SCHEMA: &str = "tier-record/1";
/// The notes ref that holds the records.
pub const DEFAULT_REF: &str = "refs/notes/tierline";
/// The tiers a record names.
pub const TIERS: [&str; 6] = [
    "commit",
    "push",
    "landing",
    "after-merge",
    "nightly",
    "release",
];
/// The tiers that can run every hook of the gate.
pub const FULL_TIERS: [&str; 3] = ["landing", "nightly", "release"];

/// A clock this far ahead of ours still writes a record of now.
pub const CLOCK_SKEW: i64 = 300;

/// One run of a tier. Only `schema`, `tree`, `tier` and `result` are needed to read a line, so that a failure
/// written without the rest still counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// [`SCHEMA`].
    pub schema: String,
    /// The commit the run was about.
    #[serde(default)]
    pub commit: String,
    /// Its tree: what the result is true of.
    pub tree: String,
    /// One of [`TIERS`].
    pub tier: String,
    /// `pass`; anything else is a failure.
    pub result: String,
    /// The program that wrote the line.
    #[serde(default)]
    pub tool: String,
    /// When the line was written, ISO 8601.
    #[serde(default)]
    pub ts: String,
    /// The seconds of the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_s: Option<f64>,
    /// What the caller calls the machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// The hooks a selective run skipped; `None` when the line does not say, and then it proves no pass.
    #[serde(default)]
    pub deferred: Option<Vec<String>>,
    /// How many hooks ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran: Option<u64>,
    /// What each hook did, when the writer says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<Vec<HookRun>>,
}

/// One hook of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookRun {
    /// The hook id.
    pub id: String,
    /// `pass`, `fail` or `skipped`.
    pub result: HookResult,
    /// The seconds it took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub s: Option<f64>,
}

/// How a hook ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookResult {
    /// It passed.
    Pass,
    /// It failed.
    Fail,
    /// It did not run.
    Skipped,
}

/// The records of a notes ref.
#[derive(Debug, Default, PartialEq)]
pub struct Records {
    /// The lines that are records.
    pub records: Vec<Record>,
    /// The other lines that are not blank.
    pub unreadable: Vec<String>,
}

/// Read JSON lines.
#[must_use]
pub fn parse(text: &str) -> Records {
    let mut found = Records::default();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        match serde_json::from_str::<Record>(line) {
            Ok(record) if record.schema == SCHEMA => found.records.push(record),
            _ => found.unreadable.push(line.to_owned()),
        }
    }
    found
}

/// What the records say of one tree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Standing<'a> {
    /// No record that counts.
    Nothing,
    /// A failure that no later full pass supersedes.
    Failed,
    /// A pass that counts: of those, the one that deferred least.
    Passed(&'a Record),
}

/// Judge a tree by the passes of `tiers`.
///
/// A failure of any tier cancels every pass that is not strictly later than it, and after a failure only a pass
/// that deferred nothing counts: a selective run may not have run what failed. A pass with no readable time, a
/// time ahead of `now` or no `deferred` list counts for nothing.
#[must_use]
pub fn standing<'a>(records: &'a [Record], tree: &str, tiers: &[&str], now: i64) -> Standing<'a> {
    let own = || records.iter().filter(move |record| record.tree == tree);
    // A failure that cannot be dated is later than every pass.
    let failed = own()
        .filter(|record| record.result != "pass")
        .map(|record| timestamp(&record.ts).unwrap_or(i64::MAX))
        .max();
    let best = own()
        .filter(|record| record.result == "pass" && tiers.contains(&record.tier.as_str()))
        .filter_map(|record| {
            let deferred = record.deferred.as_ref()?.len();
            let at = timestamp(&record.ts).filter(|at| *at <= now + CLOCK_SKEW)?;
            failed
                .is_none_or(|failed| at > failed && deferred == 0)
                .then_some((deferred, -at, record))
        })
        .min_by_key(|(deferred, age, _)| (*deferred, *age));
    match best {
        Some((_, _, record)) => Standing::Passed(record),
        None if failed.is_some() => Standing::Failed,
        None => Standing::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_900_000_000;

    fn line(tier: &str, result: &str, minute: u8, deferred: &str) -> String {
        format!(
            r#"{{"schema":"tier-record/1","commit":"c","tree":"t","tier":"{tier}","result":"{result}","ts":"2030-01-01T10:{minute:02}:00Z","deferred":{deferred}}}"#
        )
    }

    fn judge(lines: &[String]) -> (Vec<String>, &'static str) {
        let records = parse(&lines.join("\n")).records;
        match standing(&records, "t", &["landing"], NOW) {
            Standing::Nothing => (Vec::new(), "nothing"),
            Standing::Failed => (Vec::new(), "failed"),
            Standing::Passed(record) => (record.deferred.clone().unwrap(), "passed"),
        }
    }

    #[test]
    fn a_pass_counts_for_its_own_tree_and_tier() {
        assert_eq!(judge(&[line("landing", "pass", 1, "[]")]).1, "passed");
        assert_eq!(judge(&[line("commit", "pass", 1, "[]")]).1, "nothing");
        let other = line("landing", "pass", 1, "[]").replace(r#""tree":"t""#, r#""tree":"u""#);
        assert_eq!(judge(&[other]).1, "nothing");
    }

    #[test]
    fn a_failure_stands_until_a_later_full_pass() {
        let fail = line("landing", "fail", 5, "[]");
        let before = line("landing", "pass", 1, "[]");
        let same = line("landing", "pass", 5, "[]");
        let after = line("landing", "pass", 9, "[]");
        let selective = line("landing", "pass", 9, r#"["x"]"#);
        assert_eq!(judge(&[before, fail.clone()]).1, "failed");
        assert_eq!(judge(&[same, fail.clone()]).1, "failed");
        assert_eq!(judge(&[fail.clone(), selective]).1, "failed");
        assert_eq!(judge(&[fail, after.clone()]).1, "passed");
        // another tier's failure counts too, and so does one with no time or an odd result
        let nightly = line("nightly", "error", 30, "[]");
        assert_eq!(judge(&[after.clone(), nightly]).1, "failed");
        let undated = r#"{"schema":"tier-record/1","tree":"t","tier":"landing","result":"fail"}"#;
        assert_eq!(judge(&[after, undated.to_owned()]).1, "failed");
    }

    #[test]
    fn the_pass_that_deferred_least_is_named() {
        let lines = [
            line("landing", "pass", 9, r#"["a","b"]"#),
            line("landing", "pass", 1, r#"["b"]"#),
        ];
        assert_eq!(judge(&lines), (vec!["b".to_owned()], "passed"));
    }

    #[test]
    fn a_line_that_does_not_clearly_pass_is_no_proof() {
        for bad in [
            line("landing", "pass", 1, "null"),
            line("landing", "pass", 1, r#""x""#),
            line("landing", "pass", 1, "[]").replace("2030-01-01T10:01:00Z", "today"),
            line("landing", "pass", 1, "[]").replace("2030-01-01", "2099-01-01"),
            line("landing", "pass", 1, "[]").replace("tier-record/1", "tier-record/2"),
            line("landing", "PASS", 1, "[]"),
            "{\"schema\":\"tier-record/1\",\"tree\":\"t\"".to_owned(),
        ] {
            assert_ne!(judge(std::slice::from_ref(&bad)).1, "passed", "{bad}");
        }
    }

    #[test]
    fn blank_lines_are_skipped_and_others_counted() {
        let found = parse(&format!(
            "\n{}\n\nnot json\n",
            line("landing", "pass", 1, "[]")
        ));
        assert_eq!((found.records.len(), found.unreadable.len()), (1, 1));
    }
}
