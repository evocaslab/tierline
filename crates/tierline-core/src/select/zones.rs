//! `[select.zones]`: the zoned hooks no changed path concerns.
//!
//! A zone clears a hook only when there are changes and each of them is a path some zone names (`needs` or `safe`)
//! that no zone of the hook needs. A path no zone names, a symlink or a submodule clears nothing, so the hook runs.

use regex::Regex;

use super::{Hook, Request, Verdict, pattern};
use crate::flow::Zone;

/// The ids of `scoped` hooks the zones clear; an `always_run` hook is never one.
pub(super) fn cleared(request: &Request<'_>, scoped: &[(&Hook, &str, Verdict)]) -> Vec<String> {
    let zones = &request.zones.zones;
    if request.changes.is_empty() {
        return Vec::new();
    }
    let known: Vec<Regex> = zones
        .values()
        .flat_map(|zone| zone.needs.iter().chain(&zone.safe))
        .filter_map(|source| pattern(source).ok())
        .collect();
    let mut found: Vec<String> = Vec::new();
    for (hook, ..) in scoped {
        let own: Vec<&Zone> = zones
            .iter()
            .filter(|(name, zone)| {
                if zone.hooks.is_empty() {
                    **name == hook.id
                } else {
                    zone.hooks.contains(&hook.id)
                }
            })
            .map(|(_, zone)| zone)
            .collect();
        let always = scoped
            .iter()
            .any(|(other, ..)| other.id == hook.id && other.always_run);
        if own.is_empty() || always || found.contains(&hook.id) {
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
            found.push(hook.id.clone());
        }
    }
    found
}
