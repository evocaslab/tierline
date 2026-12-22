//! What the records of shadow mode prove about the zones: may `mode = "enforce"` skip their hooks?
//!
//! Only runs of the same map count, and only a hook that ran whole and passed counts for a skip.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::flow::{Periodic, ZoneFile, Zones};
use crate::record::{HookResult, Record};
use crate::time::timestamp;

/// Seconds of a day.
const DAY: i64 = 86_400;

/// What a zoned hook needs before it counts as ready.
#[derive(Debug, Clone, Copy)]
pub struct Bar {
    /// Days between the first and the last run of the map.
    pub days: u32,
    /// Trees on which the hook would have been skipped and passed.
    pub min_trees: usize,
    /// Only records from this time on (seconds since the epoch).
    pub since: Option<i64>,
}

/// The evidence about one zoned hook.
#[derive(Debug, PartialEq, Serialize)]
pub struct HookEvidence<'a> {
    /// Hook id.
    pub hook: &'a str,
    /// Trees it would have been skipped on, and passed: the skip would have lost nothing.
    pub passed: usize,
    /// Trees it would have been skipped on, and failed. One is enough to refuse.
    pub missed: BTreeSet<&'a str>,
    /// Runs that would have skipped it and do not show a whole run of it.
    pub unproven: usize,
    /// Recorded seconds of the runs a skip would have saved.
    pub saved_s: f64,
    /// A periodic tier that blocks a release or a deploy covers it.
    pub backed: bool,
    /// Why not to enforce yet; empty when ready.
    pub why: Vec<String>,
}

/// The evidence of one map.
#[derive(Debug, PartialEq, Serialize)]
pub struct Evidence<'a> {
    /// The map the records have to be of.
    pub map: String,
    /// Records of this map.
    pub runs: usize,
    /// Whole days between the first and the last of them.
    pub days: i64,
    /// Every zoned hook is ready, and there is at least one.
    pub ready: bool,
    /// One row for each zoned hook.
    pub hooks: Vec<HookEvidence<'a>>,
}

/// Judge the zones by the records. Records of another map, and lines without a readable time, are left out.
#[must_use]
pub fn evidence<'a>(
    records: &'a [Record],
    zones: &'a Zones,
    full_on: &[String],
    periodic: &BTreeMap<String, Periodic>,
    bar: Bar,
) -> Evidence<'a> {
    evidence_with_zones(records, zones, full_on, periodic, None, bar)
}

/// Like [`evidence`], also incorporating the resolved zone patterns from `zone_file` when any zone uses a
/// `zone:<name>` reference.
#[must_use]
pub fn evidence_with_zones<'a>(
    records: &'a [Record],
    zones: &'a Zones,
    full_on: &[String],
    periodic: &BTreeMap<String, Periodic>,
    zone_file: Option<&ZoneFile>,
    bar: Bar,
) -> Evidence<'a> {
    let map = zones.map_id_with_zones(full_on, zone_file);
    let runs: Vec<(&Record, i64, &[String])> = records
        .iter()
        .filter_map(|record| {
            let shadow = record.shadow.as_ref().filter(|shadow| shadow.map == map)?;
            let at = timestamp(&record.ts)?;
            bar.since.is_none_or(|since| at >= since).then_some((
                record,
                at,
                shadow.would_skip.as_slice(),
            ))
        })
        .collect();
    let first = runs.iter().map(|&(_, at, _)| at).min();
    let last = runs.iter().map(|&(_, at, _)| at).max();
    let days = first
        .zip(last)
        .map_or(0, |(first, last)| last.saturating_sub(first) / DAY);
    let unbacked = zones.unbacked(periodic);
    let hooks: Vec<HookEvidence<'a>> = zones
        .hook_ids()
        .into_iter()
        .map(|hook| {
            let mut passed = BTreeSet::new();
            let mut missed = BTreeSet::new();
            let mut unproven = 0;
            let mut saved_s = 0.0;
            for &(record, _, would_skip) in &runs {
                if !would_skip.iter().any(|id| id == hook) {
                    continue;
                }
                // a hook of several stages has one line for each
                let own: Vec<_> = record
                    .hooks
                    .iter()
                    .flatten()
                    .filter(|run| run.id == hook)
                    .collect();
                let narrowed = record.deferred.iter().flatten().any(|id| id == hook);
                if own.iter().any(|run| run.result == HookResult::Fail) {
                    missed.insert(record.tree.as_str());
                } else if own.is_empty()
                    || narrowed
                    || own.iter().any(|run| run.result != HookResult::Pass)
                {
                    unproven += 1;
                } else {
                    passed.insert(record.tree.as_str());
                    saved_s += own.iter().filter_map(|run| run.s).sum::<f64>();
                }
            }
            // a tree that failed once is a miss, even when it passed on another try
            let passed = passed.difference(&missed).count();
            let backed = !unbacked.contains(&hook);
            let mut why = Vec::new();
            if !missed.is_empty() {
                why.push(format!("would-skip but failed on {} trees", missed.len()));
            }
            if passed < bar.min_trees {
                why.push(format!(
                    "{passed} of {} trees with a would-skip pass",
                    bar.min_trees
                ));
            }
            if days < i64::from(bar.days) {
                why.push(format!("{days} of {} days of records", bar.days));
            }
            if !backed {
                why.push("no periodic tier that blocks release or deploy covers it".to_owned());
            }
            HookEvidence {
                hook,
                passed,
                missed,
                unproven,
                saved_s,
                backed,
                why,
            }
        })
        .collect();
    Evidence {
        map,
        runs: runs.len(),
        days,
        ready: !hooks.is_empty() && hooks.iter().all(|hook| hook.why.is_empty()),
        hooks,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{Bar, evidence};
    use crate::flow::{Periodic, Zone, Zones};
    use crate::record::{HookResult, HookRun, Record, SCHEMA, Shadow};

    const BAR: Bar = Bar {
        days: 2,
        min_trees: 2,
        since: None,
    };

    fn zones() -> Zones {
        let zone = Zone {
            needs: vec!["^src/".to_owned()],
            ..Zone::default()
        };
        Zones {
            enforce: false,
            source: None,
            zones: [("test".to_owned(), zone)].into(),
        }
    }

    fn nightly(blocks: &str) -> BTreeMap<String, Periodic> {
        let tier = Periodic {
            blocks: blocks.to_owned(),
            ..Periodic::default()
        };
        [("nightly".to_owned(), tier)].into()
    }

    fn run(tree: &str, day: u8, result: HookResult) -> Record {
        Record {
            schema: SCHEMA.to_owned(),
            commit: String::new(),
            tree: tree.to_owned(),
            tier: "landing".to_owned(),
            result: "pass".to_owned(),
            tool: String::new(),
            ts: format!("2030-01-0{day}T00:00:00Z"),
            run_s: None,
            machine: None,
            deferred: Some(Vec::new()),
            ran: None,
            hooks: Some(vec![HookRun {
                id: "test".to_owned(),
                result,
                s: Some(3.0),
            }]),
            shadow: Some(Shadow {
                map: zones().map_id(&[]),
                would_skip: vec!["test".to_owned()],
                zone_modes: BTreeMap::new(),
            }),
        }
    }

    fn judged(records: &[Record], blocks: &str) -> (bool, Vec<String>) {
        let zones = zones();
        let found = evidence(records, &zones, &[], &nightly(blocks), BAR);
        let why = found.hooks.into_iter().flat_map(|hook| hook.why).collect();
        (found.ready, why)
    }

    #[test]
    fn enough_passes_over_enough_days_with_a_backstop_are_ready() {
        let records = [run("a", 1, HookResult::Pass), run("b", 3, HookResult::Pass)];
        assert_eq!(judged(&records, "release"), (true, Vec::new()));
        assert_eq!(
            judged(&records, "nothing"),
            (
                false,
                vec!["no periodic tier that blocks release or deploy covers it".to_owned()]
            )
        );
    }

    #[test]
    fn one_failed_skip_refuses_even_after_a_pass_of_that_tree() {
        let records = [
            run("a", 1, HookResult::Fail),
            run("a", 2, HookResult::Pass),
            run("b", 2, HookResult::Pass),
            run("c", 3, HookResult::Pass),
        ];
        assert_eq!(
            judged(&records, "release"),
            (false, vec!["would-skip but failed on 1 trees".to_owned()])
        );
    }

    #[test]
    fn what_did_not_run_whole_or_is_of_another_map_is_no_evidence() {
        let mut narrowed = run("a", 1, HookResult::Pass);
        narrowed.deferred = Some(vec!["test".to_owned()]);
        let mut other = run("b", 3, HookResult::Fail);
        other.shadow = Some(Shadow {
            map: "old".to_owned(),
            would_skip: vec!["test".to_owned()],
            zone_modes: BTreeMap::new(),
        });
        let records = [narrowed, other, run("c", 3, HookResult::Skipped)];
        assert_eq!(
            judged(&records, "release"),
            (
                false,
                vec!["0 of 2 trees with a would-skip pass".to_owned()]
            )
        );
    }

    #[test]
    fn the_map_id_follows_the_patterns_and_not_the_mode() {
        let mut changed = zones();
        changed.enforce = true;
        assert_eq!(changed.map_id(&[]), zones().map_id(&[]));
        assert_ne!(changed.map_id(&["^x".to_owned()]), zones().map_id(&[]));
    }

    #[test]
    fn the_map_id_follows_what_decides_a_skip_besides_the_patterns() {
        let plain = zones().map_id(&[]);
        let edits: [fn(&mut Zone); 3] = [
            |zone| zone.extra_inputs = vec!["^shared/".to_owned()],
            |zone| zone.requires_periodic = Some("nightly".to_owned()),
            |zone| zone.max_age_s = Some(3600.0),
        ];
        let ids: BTreeSet<String> = edits
            .into_iter()
            .map(|edit| {
                let mut changed = zones();
                changed.zones.values_mut().for_each(edit);
                changed.map_id(&[])
            })
            .collect();
        assert_eq!(ids.len(), 3);
        assert!(!ids.contains(&plain));
    }

    #[test]
    fn a_map_without_those_keys_keeps_its_id() {
        assert_eq!(zones().map_id(&[]), "cbdd5f478555237a");
    }

    #[test]
    fn the_map_id_covers_resolved_zone_file_patterns_when_zone_refs_are_used() {
        use crate::flow::ZoneFile;

        let zone = Zone {
            needs: vec!["zone:rust".to_owned()],
            safe: vec!["zone:docs".to_owned()],
            ..Zone::default()
        };
        let z = Zones {
            enforce: false,
            source: None,
            zones: [("test".to_owned(), zone)].into(),
        };
        let zf_a = ZoneFile::parse(
            "zones:\n  rust:\n    paths: ['^src/']\n  docs:\n    paths: ['^docs/']\n",
        )
        .unwrap();
        let zf_b = ZoneFile::parse(
            "zones:\n  rust:\n    paths: ['^crates/']\n  docs:\n    paths: ['^docs/']\n",
        )
        .unwrap();
        let zf_reordered = ZoneFile::parse(
            "zones:\n  docs:\n    paths: ['^docs/']\n  rust:\n    paths: ['^src/']\n",
        )
        .unwrap();
        let id_a = z.map_id_with_zones(&[], Some(&zf_a));
        let id_b = z.map_id_with_zones(&[], Some(&zf_b));
        let id_reordered = z.map_id_with_zones(&[], Some(&zf_reordered));
        let id_missing = z.map_id_with_zones(&[], None);
        assert_ne!(id_a, id_b);
        assert_ne!(id_a, id_reordered);
        assert_ne!(id_a, id_missing);

        // Mode change still preserves the id.
        let mut enforced = z;
        enforced.enforce = true;
        assert_eq!(enforced.map_id_with_zones(&[], Some(&zf_a)), id_a);

        // Without any zone: ref, the zone file does not change the id.
        let regex_only = zones();
        assert_eq!(
            regex_only.map_id_with_zones(&[], Some(&zf_a)),
            regex_only.map_id_with_zones(&[], None)
        );
    }
}
