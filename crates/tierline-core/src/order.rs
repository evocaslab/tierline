//! Fail-first order: the hooks likely to fail soonest for the least time run first.
//!
//! A hook that failed in the newest record of the branch is first of all. The others go by
//! (failures in the last records + 1) / (median seconds of its passes, rounded up, + 1), the higher the earlier.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;

use crate::record::{HookResult, Record};
use crate::shard::times_from_records;
use crate::time::timestamp;

/// What the records say about the order; empty without per-hook results, and then nothing moves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ranking {
    failed_last: HashSet<String>,
    failures: HashMap<String, f64>,
    seconds: HashMap<String, f64>,
    /// The seconds of a hook never seen passing: the largest measured.
    unmeasured: f64,
}

impl Ranking {
    /// The ranking of `records`. `branch` names the newest commits of the branch; the last `last` records with hooks
    /// count.
    #[must_use]
    pub fn of(records: &[Record], branch: &[String], last: NonZeroUsize) -> Self {
        let mut with_hooks: Vec<&Record> = records.iter().filter(|r| r.hooks.is_some()).collect();
        // newest first; of equal times the later line
        with_hooks.reverse();
        with_hooks.sort_by_key(|record| std::cmp::Reverse(timestamp(&record.ts)));
        let failed = |record: &Record| -> Vec<String> {
            let hooks = record.hooks.iter().flatten();
            hooks
                .filter(|hook| hook.result == HookResult::Fail)
                .map(|hook| hook.id.clone())
                .collect()
        };
        let failed_last = with_hooks
            .iter()
            .find(|record| branch.contains(&record.commit))
            .map_or_default(|record| failed(record).into_iter().collect());
        let mut failures: HashMap<String, f64> = HashMap::new();
        for id in with_hooks.iter().take(last.get()).flat_map(|r| failed(r)) {
            *failures.entry(id).or_default() += 1.0;
        }
        let seconds: HashMap<String, f64> = times_from_records(records, last)
            .into_iter()
            .map(|(id, time)| (id, time.s))
            .collect();
        let unmeasured = seconds.values().copied().fold(0.0, f64::max);
        Self {
            failed_last,
            failures,
            seconds,
            unmeasured,
        }
    }

    /// Whether the records say nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.failed_last.is_empty() && self.failures.is_empty() && self.seconds.is_empty()
    }

    fn score(&self, id: &str) -> f64 {
        let failures = self.failures.get(id).copied().unwrap_or(0.0);
        let seconds = self.seconds.get(id).copied().unwrap_or(self.unmeasured);
        // in whole seconds: hooks that differ by noise tie and keep their order
        (failures + 1.0) / (seconds.ceil() + 1.0)
    }

    /// Put `items` in fail-first order by the hook id `id` reads from each; equal ones keep their order.
    pub fn sort<T>(&self, items: &mut [T], id: impl Fn(&T) -> &str) {
        if self.is_empty() {
            return;
        }
        items.sort_by(|a, b| {
            let (a, b) = (id(a), id(b));
            self.failed_last
                .contains(b)
                .cmp(&self.failed_last.contains(a))
                .then_with(|| self.score(b).total_cmp(&self.score(a)))
        });
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use super::Ranking;
    use crate::record::parse;

    fn line(commit: &str, ts: &str, hooks: &str) -> String {
        format!(
            "{{\"schema\":\"tier-record/1\",\"commit\":\"{commit}\",\"tree\":\"t\",\"tier\":\"landing\",\"result\":\"fail\",\"ts\":\"{ts}\",\"hooks\":[{hooks}]}}\n"
        )
    }

    fn hook(id: &str, result: &str, seconds: u32) -> String {
        format!("{{\"id\":\"{id}\",\"result\":\"{result}\",\"s\":{seconds}}}")
    }

    fn order(ranking: &Ranking) -> Vec<&'static str> {
        let mut ids = ["slow", "flaky", "quick", "new"];
        ranking.sort(&mut ids, |id| id);
        ids.to_vec()
    }

    #[test]
    fn the_last_failure_goes_first_then_failures_for_the_time() {
        let old = [
            hook("slow", "pass", 99),
            hook("flaky", "pass", 9),
            hook("quick", "pass", 1),
        ]
        .join(",");
        let text = [
            line("a", "2026-12-01T00:00:00Z", &old),
            line("b", "2026-12-02T00:00:00Z", &hook("flaky", "fail", 9)),
            line("c", "2026-12-03T00:00:00Z", &hook("slow", "fail", 99)),
        ]
        .concat();
        let records = parse(&text).records;
        let last = NonZeroUsize::MIN.saturating_add(19);
        // flaky: 2/10, quick: 1/2, slow: 2/100, new: 1/100
        let other = Ranking::of(&records, &[], last);
        assert_eq!(order(&other), ["quick", "flaky", "slow", "new"]);
        let mine = Ranking::of(&records, &["c".to_owned()], last);
        assert_eq!(order(&mine), ["slow", "quick", "flaky", "new"]);
        let none = Ranking::of(&[], &[], last);
        assert_eq!(order(&none), ["slow", "flaky", "quick", "new"]);
    }
}
