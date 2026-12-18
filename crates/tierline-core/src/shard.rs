//! Split the hooks of a config into shards by their measured seconds, the longest first.
//!
//! Every hook of the asked stages lands in a shard, and `within_budget` is true only when the measured times show it.

use std::collections::{BTreeMap, HashMap};
use std::num::{NonZeroU32, NonZeroUsize};

use serde::{Deserialize, Serialize};

use crate::order::Ranking;
use crate::record::{HookResult, Record};
use crate::select::{self, Runner, Staged};
use crate::time::timestamp;

/// The largest time a row may state; sums of such times stay finite.
const MAX_SECONDS: f64 = 1e9;

/// One row of the times file. Other keys are ignored.
#[derive(Deserialize)]
struct Row {
    hook: String,
    s: f64,
    cores: Option<NonZeroU32>,
}

/// What one hook id takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Time {
    /// Seconds of one call.
    pub s: f64,
    /// Cores it uses.
    pub cores: NonZeroU32,
}

/// The measured times by hook id.
pub type Times = HashMap<String, Time>;

/// Read the JSON lines `{"hook","s","cores"}`; `cores` is 1 when absent. Of several rows of a hook the largest
/// seconds and cores count.
///
/// # Errors
/// A line that is not such a row, or seconds outside 0 to 1e9: a row left out could make a plan look faster.
pub fn read_times(text: &str) -> Result<Times, String> {
    let mut times = Times::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row = serde_json::from_str::<Row>(line)
            .ok()
            .filter(|row| (0.0..=MAX_SECONDS).contains(&row.s))
            .ok_or_else(|| {
                format!(
                    "line {}: not {{\"hook\":\"ID\",\"s\":SECONDS,\"cores\":N}} with SECONDS from 0 to 1e9 and N from 1",
                    index + 1
                )
            })?;
        let cores = row.cores.unwrap_or(NonZeroU32::MIN);
        let time = times.entry(row.hook).or_insert(Time { s: row.s, cores });
        time.s = time.s.max(row.s);
        time.cores = time.cores.max(cores);
    }
    Ok(times)
}

/// The times of the hooks by the records: the median of the last `last` passes of each, one core each.
#[must_use]
pub fn times_from_records(records: &[Record], last: NonZeroUsize) -> Times {
    let mut ordered: Vec<&Record> = records.iter().collect();
    ordered.sort_by_key(|record| std::cmp::Reverse(timestamp(&record.ts)));
    let mut runs: HashMap<&str, Vec<f64>> = HashMap::new();
    for hook in ordered.iter().flat_map(|record| {
        // a hook listed as deferred ran in part (narrowed): its seconds are not those of the hook
        let partial = record.deferred.as_deref().unwrap_or_default();
        record
            .hooks
            .iter()
            .flatten()
            .filter(move |hook| !partial.contains(&hook.id))
    }) {
        let seconds = hook.s.filter(|s| (0.0..=MAX_SECONDS).contains(s));
        if let (HookResult::Pass, Some(s)) = (hook.result, seconds) {
            let found = runs.entry(&hook.id).or_default();
            if found.len() < last.get() {
                found.push(s);
            }
        }
    }
    runs.into_iter()
        .filter_map(|(id, mut found)| {
            found.sort_by(f64::total_cmp);
            // the upper median: a plan must not look faster than the runs were
            let s = found.get(found.len() / 2).copied()?;
            let cores = NonZeroU32::MIN;
            Some((id.to_owned(), Time { s, cores }))
        })
        .collect()
}

/// What a plan is made from.
#[derive(Debug)]
pub struct Request<'a> {
    /// The text of the hook config, `None` without one.
    pub config: Option<&'a str>,
    /// Every file of the checkout, to find nested configs.
    pub files: &'a [String],
    /// The measured times.
    pub times: &'a Times,
    /// The number of shards; without it the fewest that meet the budget.
    pub shards: Option<NonZeroUsize>,
    /// The seconds the run may take.
    pub budget_s: Option<f64>,
    /// The cores of the machine that runs the shards.
    pub cores: NonZeroU32,
    /// The stages of the gate, in the order to run them.
    pub stages: &'a [&'a str],
    /// The program of the commands.
    pub runner: Runner,
    /// Hook ids left out: `skipped` of a selective run.
    pub deferred: &'a [String],
    /// Named groups of hook ids that go to one shard.
    pub locks: &'a BTreeMap<String, Vec<String>>,
    /// The fail-first order inside a shard; empty keeps the config order.
    pub ranking: &'a Ranking,
}

/// One shard; shards run side by side.
#[derive(Debug, PartialEq, Serialize)]
pub struct Shard {
    /// The hook ids, in config order.
    pub hooks: Vec<String>,
    /// The seconds it should take; `None` when nothing is measured.
    pub predicted_s: Option<f64>,
    /// Argument vectors, to run in order.
    pub command: Vec<Vec<String>>,
}

/// The answer.
#[derive(Debug, PartialEq, Serialize)]
pub struct Plan {
    /// The asked budget.
    pub budget_s: Option<f64>,
    /// The asked cores.
    pub cores: NonZeroU32,
    /// The seconds of the longest shard; `None` when nothing is measured.
    pub makespan_s: Option<f64>,
    /// `None` without a budget. True only with every hook measured, the makespan within the budget and enough cores.
    pub within_budget: Option<bool>,
    /// No shard is empty.
    pub shards: Vec<Shard>,
    /// Hooks without a time; each counts as the largest measured one.
    pub unmeasured: Vec<String>,
}

/// What goes to one shard as a whole: a hook id, or the hooks of a lock group.
struct Unit<'a> {
    hooks: Vec<Staged<'a>>,
    /// The seconds of all its calls; 1 for each when nothing is measured, only to spread the hooks.
    seconds: f64,
    cores: u32,
}

/// The units of one shard and their seconds.
#[derive(Clone, Default)]
struct Bin {
    units: Vec<usize>,
    seconds: f64,
}

/// Longest processing time first: each unit goes to the shard with the least work so far.
fn longest_first(units: &[Unit<'_>], count: usize) -> Vec<Bin> {
    let mut order: Vec<usize> = (0..units.len()).collect();
    // a stable sort: equal times stay in config order
    order.sort_by(|&a, &b| units[b].seconds.total_cmp(&units[a].seconds));
    let mut bins = vec![Bin::default(); count];
    for index in order {
        let least = bins.iter_mut().min_by(|a, b| {
            a.seconds
                .total_cmp(&b.seconds)
                .then(a.units.len().cmp(&b.units.len()))
        });
        if let Some(bin) = least {
            bin.units.push(index);
            bin.seconds += units[index].seconds;
        }
    }
    bins.retain(|bin| !bin.units.is_empty());
    bins
}

fn makespan(bins: &[Bin]) -> f64 {
    bins.iter().map(|bin| bin.seconds).fold(0.0, f64::max)
}

/// The fewest shards within the budget, else the fewest with the shortest makespan, never more than `most`.
fn fewest(units: &[Unit<'_>], budget_s: f64, most: usize) -> Vec<Bin> {
    let mut best = longest_first(units, most.min(1));
    for count in 2..=most {
        if makespan(&best) <= budget_s {
            break;
        }
        let next = longest_first(units, count);
        if makespan(&next) < makespan(&best) {
            best = next;
        }
    }
    best
}

/// Join the units of each lock group; groups that share a hook become one.
fn lock<'a>(mut units: Vec<Unit<'a>>, locks: &BTreeMap<String, Vec<String>>) -> Vec<Unit<'a>> {
    for ids in locks.values() {
        let (found, mut rest): (Vec<_>, Vec<_>) = units
            .into_iter()
            .partition(|unit| unit.hooks.iter().any(|hook| ids.contains(&hook.id)));
        let joined = found.into_iter().reduce(|mut all, unit| {
            all.hooks.extend(unit.hooks);
            all.seconds += unit.seconds;
            all.cores = all.cores.max(unit.cores);
            all
        });
        rest.extend(joined);
        units = rest;
    }
    units
}

/// Place every hook of the asked stages.
///
/// # Errors
/// There is no config, or it does not name every hook that would run.
pub fn shard(request: &Request<'_>) -> Result<Plan, String> {
    let mut hooks = select::staged(request.config, request.files, request.stages)?;
    hooks.retain(|hook| !request.deferred.contains(&hook.id));
    let largest_s = request.times.values().map(|time| time.s).reduce(f64::max);
    let largest_cores = request.times.values().map(|time| time.cores).max();
    let unmeasured: Vec<String> = hooks
        .iter()
        .filter(|hook| !request.times.contains_key(&hook.id))
        .map(|hook| hook.id.clone())
        .collect();
    // no time at all to go by
    let blind = largest_s.is_none() && !hooks.is_empty();
    let units: Vec<Unit<'_>> = hooks
        .into_iter()
        .map(|hook| {
            let time = request.times.get(&hook.id);
            let one = time.map(|time| time.s).or(largest_s).unwrap_or(1.0);
            let cores = time.map(|time| time.cores).or(largest_cores);
            Unit {
                seconds: hook.stages.iter().map(|_| one).sum(),
                cores: cores.map_or(1, NonZeroU32::get),
                hooks: vec![hook],
            }
        })
        .collect();
    // the place of each hook in the config, which a joined group would lose
    let order: Vec<String> = units
        .iter()
        .flat_map(|unit| unit.hooks.iter().map(|hook| hook.id.clone()))
        .collect();
    let units = lock(units, request.locks);
    let widest = units.iter().map(|unit| unit.cores).max().unwrap_or(1);
    // shards that may run side by side without more cores than there are
    let room = usize::try_from(request.cores.get() / widest).unwrap_or(usize::MAX);
    let most = room.max(1).min(units.len());
    let bins = match (request.shards, request.budget_s) {
        (Some(count), _) => longest_first(&units, count.get().min(units.len())),
        (None, Some(budget_s)) if !blind => fewest(&units, budget_s, most),
        (None, _) => longest_first(&units, most),
    };
    let makespan_s = (!blind).then(|| makespan(&bins));
    let within_budget = request.budget_s.map(|budget_s| {
        unmeasured.is_empty()
            && makespan_s.is_some_and(|seconds| seconds <= budget_s)
            && (bins.is_empty() || bins.len() <= room)
    });
    let shards = bins
        .into_iter()
        .map(|mut bin| {
            let mut hooks: Vec<&Staged<'_>> = bin
                .units
                .drain(..)
                .flat_map(|index| &units[index].hooks)
                .collect();
            hooks.sort_by_key(|hook| order.iter().position(|id| *id == hook.id));
            request.ranking.sort(&mut hooks, |hook| &hook.id);
            let calls: Vec<(&str, &str)> = hooks
                .iter()
                .flat_map(|hook| hook.stages.iter().map(|&stage| (hook.id.as_str(), stage)))
                .collect();
            Shard {
                hooks: hooks.iter().map(|hook| hook.id.clone()).collect(),
                predicted_s: (!blind).then_some(bin.seconds),
                // one call each keeps an order: a runner runs the ids of one call in its own
                command: if request.ranking.is_empty() {
                    select::commands(request.runner, request.stages, &calls)
                } else {
                    calls
                        .iter()
                        .flat_map(|&call| select::commands(request.runner, &[call.1], &[call]))
                        .collect()
                },
            }
        })
        .collect();
    Ok(Plan {
        budget_s: request.budget_s,
        cores: request.cores,
        makespan_s,
        within_budget,
        shards,
        unmeasured,
    })
}

#[cfg(test)]
mod tests;
