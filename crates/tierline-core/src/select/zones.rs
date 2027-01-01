//! `[select.zones]`: the zoned hooks no changed path concerns.
//!
//! A zone clears a hook only when there are changes and each of them is a path some zone names (`needs` or `safe`)
//! that no zone of the hook needs. A path no zone names, a symlink or a submodule clears nothing, so the hook runs.

use std::collections::BTreeSet;

use regex::Regex;

use super::{Change, Hook, PeriodicState, Request, Verdict, pattern};
use crate::flow::{Zone, ZoneFile, Zones, zone_ref};
use crate::record::{CLOCK_SKEW, HookResult, Record};
use crate::time::timestamp;

/// Evaluate whether `records` satisfy a zone's `requires-periodic` condition.
///
/// Any missing, stale, red, foreign-host, undated, hook-less, or non-ancestor record fails open (`ok = false`).
#[must_use]
pub fn periodic_state(
    records: &[Record],
    tier: &str,
    max_age_s: f64,
    host: Option<&str>,
    now: i64,
    is_ancestor: impl Fn(&str) -> bool,
) -> PeriodicState {
    let fail = |reason: String| PeriodicState {
        ok: false,
        passed_hooks: Vec::new(),
        has_hooks: false,
        reason: Some(reason),
    };
    let at_of = |record: &Record| timestamp(&record.ts).filter(|at| *at <= now + CLOCK_SKEW);
    let own = || records.iter().filter(|record| record.tier == tier);
    // a failure that cannot be dated may be the newest record
    if let Some(record) = own().find(|record| record.result != "pass" && at_of(record).is_none()) {
        let name = if record.commit.is_empty() {
            &record.tree
        } else {
            &record.commit
        };
        let short = name.get(..12).unwrap_or(name);
        return fail(format!(
            "a failed {tier} record of {short} has no usable time"
        ));
    }
    // among records of one second a failure wins
    let latest = own()
        .filter_map(|record| Some((at_of(record)?, record)))
        .max_by_key(|(at, record)| (*at, record.result != "pass"));
    let Some((at, record)) = latest else {
        return fail(format!("no {tier} record"));
    };
    if record.result != "pass" {
        return fail(format!("latest {tier} record failed"));
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "epoch deltas are far below 2^52 seconds"
    )]
    let age_s = (now.saturating_sub(at)) as f64;
    if age_s > max_age_s {
        return fail(format!("latest {tier} record is older than {max_age_s}s"));
    }
    let same_host = host.is_some() && record.machine.as_deref() == host;
    if !same_host {
        return fail(format!("latest {tier} record is not from this host"));
    }
    if record.commit.is_empty() || !is_ancestor(&record.commit) {
        return fail(format!(
            "latest {tier} record is not an ancestor of merge-base"
        ));
    }
    let Some(hooks) = &record.hooks else {
        return fail(format!("latest {tier} record has no per-hook results"));
    };
    // a hook the run deferred has no pass, and without the list none is shown to have one
    let passed_hooks = hooks
        .iter()
        .filter(|hook| {
            // an id passed only when each of its stage runs did
            hooks
                .iter()
                .filter(|other| other.id == hook.id)
                .all(|other| other.result == HookResult::Pass)
                && record
                    .deferred
                    .as_ref()
                    .is_some_and(|left| !left.contains(&hook.id))
        })
        .map(|hook| hook.id.clone())
        .collect();
    PeriodicState {
        ok: true,
        passed_hooks,
        has_hooks: true,
        reason: None,
    }
}

/// Whether any zone covering `id` has an `extra-inputs` pattern that matches one of `changes` (or cannot be trusted).
pub(super) fn extra_input_match(zones: &Zones, id: &str, changes: &[Change]) -> Option<Verdict> {
    let mut unknown = None;
    for (name, zone) in &zones.zones {
        if !covers(name, zone, id) {
            continue;
        }
        for source in &zone.extra_inputs {
            let Ok(regex) = pattern(source) else {
                unknown = Some(format!("extra-inputs: {source}"));
                continue;
            };
            if let Some(change) = changes.iter().find(|change| regex.is_match(&change.path)) {
                return Some(Verdict::Selected(format!("extra-inputs: {}", change.path)));
            }
        }
    }
    unknown.map(Verdict::Unknown)
}

/// Pre-compiled zone definitions in file order. `None` when the zone file is missing, unreadable, or has an
/// untrusted regex.
type CompiledZones<'a> = Vec<(&'a str, Vec<Regex>)>;

fn compile_zone_file(zone_file: Option<&ZoneFile>) -> Option<CompiledZones<'_>> {
    let zf = zone_file?;
    let mut compiled = Vec::with_capacity(zf.zones.len());
    for zone in &zf.zones {
        let mut regexes = Vec::with_capacity(zone.paths.len());
        for source in &zone.paths {
            regexes.push(pattern(source).ok()?);
        }
        compiled.push((zone.name.as_str(), regexes));
    }
    Some(compiled)
}

fn winner<'a>(compiled: &[(&'a str, Vec<Regex>)], path: &str) -> Option<&'a str> {
    compiled
        .iter()
        .find(|(_, regexes)| regexes.iter().any(|re| re.is_match(path)))
        .map(|(name, _)| *name)
}

fn has_zone(compiled: &[(&str, Vec<Regex>)], name: &str) -> bool {
    compiled.iter().any(|(known, _)| *known == name)
}

/// Whether `source` matches `path` for the purpose of marking a path "known".
/// Unresolvable `zone:<name>` references and untrusted regexes never make a path known.
fn entry_matches_known(source: &str, compiled: Option<&CompiledZones<'_>>, path: &str) -> bool {
    if let Some(name) = zone_ref(source) {
        return compiled
            .is_some_and(|zones| has_zone(zones, name) && winner(zones, path) == Some(name));
    }
    pattern(source).is_ok_and(|regex| regex.is_match(path))
}

/// Whether `source` matches `path` for the purpose of a zone's `needs`.
/// Unresolvable `zone:<name>` references and untrusted regexes count as matching (failing open).
fn entry_matches_need(source: &str, compiled: Option<&CompiledZones<'_>>, path: &str) -> bool {
    if let Some(name) = zone_ref(source) {
        return compiled
            .is_none_or(|zones| !has_zone(zones, name) || winner(zones, path) == Some(name));
    }
    match pattern(source) {
        Ok(regex) => regex.is_match(path),
        Err(_) => true,
    }
}

/// Whether any `zone:<name>` reference in `own` cannot be resolved against `compiled`.
fn has_unresolved_ref(own: &[&Zone], compiled: Option<&CompiledZones<'_>>) -> bool {
    own.iter()
        .flat_map(|zone| zone.needs.iter().chain(&zone.safe))
        .any(|source| {
            let Some(name) = zone_ref(source) else {
                return false;
            };
            compiled.is_none_or(|zones| !has_zone(zones, name))
        })
}

/// Whether the zones say the hook `id`, which has a zone, need not see this one change.
pub(super) fn unconcerned(request: &Request<'_>, id: &str, change: &Change) -> bool {
    let zones = request.zones;
    let compiled = compile_zone_file(request.zone_file);
    let own: Vec<&Zone> = zones
        .zones
        .iter()
        .filter(|(name, zone)| covers(name, zone, id))
        .map(|(_, zone)| zone)
        .collect();
    !own.is_empty()
        && zones
            .zones
            .iter()
            .filter(|(name, zone)| covers(name, zone, id))
            .all(|(name, zone)| periodic_allows(request, name, zone, id))
        && !has_unresolved_ref(&own, compiled.as_ref())
        && !change.symlink
        && !change.submodule
        && zones
            .zones
            .values()
            .flat_map(|zone| zone.needs.iter().chain(&zone.safe))
            .any(|source| entry_matches_known(source, compiled.as_ref(), &change.path))
        && own
            .iter()
            .flat_map(|zone| &zone.needs)
            .all(|source| !entry_matches_need(source, compiled.as_ref(), &change.path))
        // an extra input concerns the hook wherever it is; a pattern that cannot be read may match
        && own
            .iter()
            .flat_map(|zone| &zone.extra_inputs)
            .all(|source| pattern(source).is_ok_and(|regex| !regex.is_match(&change.path)))
}

/// Whether the zone is about the hook `id`.
fn covers(name: &str, zone: &Zone, id: &str) -> bool {
    if zone.hooks.is_empty() {
        name == id
    } else {
        zone.hooks.iter().any(|hook| hook == id)
    }
}

/// Whether `zone`'s periodic requirement (if any) allows skipping `hook_id`.
fn periodic_allows(request: &Request<'_>, name: &str, zone: &Zone, hook_id: &str) -> bool {
    if zone.requires_periodic.is_none() {
        return true;
    }
    let Some(state) = request.periodic.get(name) else {
        return false;
    };
    state.ok && state.has_hooks && state.passed_hooks.iter().any(|id| id == hook_id)
}

/// The ids of `scoped` hooks the zones clear, partitioned into `(enforced_skipped, shadow_would_skip)`.
///
/// An `always_run` hook or a hook in `forced` (redefined or matched by `extra-inputs`) is never cleared.
/// A hook covered by multiple zones is skipped only when every covering zone is enforced.
pub(super) fn cleared(
    request: &Request<'_>,
    scoped: &[(&Hook, &str, Verdict)],
    forced: &BTreeSet<String>,
) -> (Vec<String>, Vec<String>) {
    let zones = &request.zones.zones;
    if request.changes.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let compiled = compile_zone_file(request.zone_file);
    let mut enforced: Vec<String> = Vec::new();
    let mut would_skip: Vec<String> = Vec::new();
    for (hook, ..) in scoped {
        let own: Vec<&Zone> = zones
            .iter()
            .filter(|(name, zone)| covers(name, zone, &hook.id))
            .map(|(_, zone)| zone)
            .collect();
        let always = scoped
            .iter()
            .any(|(other, ..)| other.id == hook.id && other.always_run);
        if own.is_empty()
            || always
            || forced.contains(&hook.id)
            || enforced.contains(&hook.id)
            || would_skip.contains(&hook.id)
            || has_unresolved_ref(&own, compiled.as_ref())
        {
            continue;
        }
        let proven = zones
            .iter()
            .filter(|(name, zone)| covers(name, zone, &hook.id))
            .all(|(name, zone)| periodic_allows(request, name, zone, &hook.id));
        if !proven {
            continue;
        }
        let clear = request.changes.iter().all(|change| {
            !change.symlink
                && !change.submodule
                && zones
                    .values()
                    .flat_map(|zone| zone.needs.iter().chain(&zone.safe))
                    .any(|source| entry_matches_known(source, compiled.as_ref(), &change.path))
                && own
                    .iter()
                    .flat_map(|zone| &zone.needs)
                    .all(|source| !entry_matches_need(source, compiled.as_ref(), &change.path))
        });
        if clear {
            if own.iter().all(|zone| request.zones.zone_enforced(zone)) {
                enforced.push(hook.id.clone());
            } else {
                would_skip.push(hook.id.clone());
            }
        }
    }
    (enforced, would_skip)
}
