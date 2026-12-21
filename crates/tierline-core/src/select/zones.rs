//! `[select.zones]`: the zoned hooks no changed path concerns.
//!
//! A zone clears a hook only when there are changes and each of them is a path some zone names (`needs` or `safe`)
//! that no zone of the hook needs. A path no zone names, a symlink or a submodule clears nothing, so the hook runs.

use std::collections::BTreeSet;

use regex::Regex;

use super::{Change, Hook, PeriodicState, Request, Verdict, pattern};
use crate::flow::{Zone, Zones};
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
    let latest = records
        .iter()
        .filter(|record| record.tier == tier)
        .filter_map(|record| {
            let at = timestamp(&record.ts).filter(|at| *at <= now + CLOCK_SKEW)?;
            Some((at, record))
        })
        .max_by_key(|(at, _)| *at);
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
    let passed_hooks = hooks
        .iter()
        .filter(|hook| hook.result == HookResult::Pass)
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

/// Whether the zones say the hook `id`, which has a zone, need not see this one change.
pub(super) fn unconcerned(zones: &Zones, id: &str, change: &Change) -> bool {
    let trusted = |source: &String| pattern(source).ok();
    let own: Vec<&Zone> = zones
        .zones
        .iter()
        .filter(|(name, zone)| covers(name, zone, id))
        .map(|(_, zone)| zone)
        .collect();
    !own.is_empty()
        && !change.symlink
        && !change.submodule
        && zones
            .zones
            .values()
            .flat_map(|zone| zone.needs.iter().chain(&zone.safe))
            .filter_map(trusted)
            .any(|one| one.is_match(&change.path))
        && own
            .iter()
            .flat_map(|zone| &zone.needs)
            .all(|source| trusted(source).is_some_and(|one| !one.is_match(&change.path)))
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
fn periodic_allows(request: &Request<'_>, zone: &Zone, hook_id: &str) -> bool {
    let Some(tier) = zone.requires_periodic.as_deref() else {
        return true;
    };
    let Some(state) = request.periodic.get(tier) else {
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
    let known: Vec<Regex> = zones
        .values()
        .flat_map(|zone| zone.needs.iter().chain(&zone.safe))
        .filter_map(|source| pattern(source).ok())
        .collect();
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
        {
            continue;
        }
        if !own
            .iter()
            .all(|zone| periodic_allows(request, zone, &hook.id))
        {
            continue;
        }
        // a pattern that cannot be trusted counts as one that matches
        let needs: Vec<Option<Regex>> = own
            .iter()
            .flat_map(|zone| &zone.needs)
            .map(|source| pattern(source).ok())
            .collect();
        let clear = request.changes.iter().all(|change| {
            !change.symlink
                && !change.submodule
                && known.iter().any(|one| one.is_match(&change.path))
                && needs
                    .iter()
                    .all(|one| one.as_ref().is_some_and(|one| !one.is_match(&change.path)))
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
