//! `[select]` and `[periodic.<name>]` of `dev-flow.toml`.

use std::collections::{BTreeMap, BTreeSet};

use toml::{Table, Value};

use super::{FlowError, invalid, seconds, table, text};
use crate::select::pattern;

const SELECT_KEYS: [&str; 5] = ["full-on", "unmapped", "mode", "zones", "narrow"];
const NARROW_KEYS: [&str; 2] = ["cargo", "mode"];
const ZONE_KEYS: [&str; 7] = [
    "hooks",
    "needs",
    "safe",
    "mode",
    "requires-periodic",
    "max-age",
    "extra-inputs",
];
const PERIODIC_KEYS: [&str; 5] = ["command", "cadence", "max-age", "blocks", "covers"];
const CADENCES: [&str; 4] = ["merge", "daily", "weekly", "monthly"];
const BLOCKS: [&str; 3] = ["release", "deploy", "nothing"];

/// Whether a zone skips hooks (`Enforce`) or only reports them (`Shadow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneMode {
    /// Report `would_skip`; still run the hooks.
    Shadow,
    /// Skip cleared hooks.
    Enforce,
}

/// The zones of `[select]`: which paths a zoned hook looks at.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zones {
    /// `mode = "enforce"`: a zoned hook really is skipped; the default only reports it.
    pub enforce: bool,
    /// The `[select.zones.<name>]` tables.
    pub zones: BTreeMap<String, Zone>,
}

/// One `[select.zones.<name>]`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Zone {
    /// The hook ids; empty means the zone name is the hook id.
    pub hooks: Vec<String>,
    /// Patterns of the paths the hooks need to see.
    pub needs: Vec<String>,
    /// Patterns of paths known to be of no concern to any check of this zone.
    pub safe: Vec<String>,
    /// Per-zone mode override; `None` inherits `[select] mode`.
    pub mode: Option<ZoneMode>,
    /// Name of a periodic/nightly tier whose recent green run on this host is required to skip hooks in this zone.
    pub requires_periodic: Option<String>,
    /// Optional per-zone override for the maximum age of the periodic record, in seconds.
    pub max_age_s: Option<f64>,
    /// Additional patterns that force this zone's hooks to run even when their own `files:` filter does not match.
    pub extra_inputs: Vec<String>,
}

/// One `[periodic.<name>]`: a tier that runs on a clock rather than on each change.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Periodic {
    /// The command line that runs it.
    pub command: String,
    /// `merge`, `daily`, `weekly` or `monthly`.
    pub cadence: String,
    /// The seconds after which its last pass is too old.
    pub max_age_s: f64,
    /// `release`, `deploy` or `nothing`: what a missing pass stops.
    pub blocks: String,
    /// The hook ids it covers; empty means all.
    pub covers: Vec<String>,
}

impl Zones {
    /// A name of the map: the same while `full_on` and the zones are the same. `mode` is not part of it, so
    /// switching to `enforce` keeps the evidence gathered in shadow mode. `extra-inputs`, `requires-periodic` and
    /// `max-age` are part of it where set, since loosening one skips what the evidence never covered.
    #[must_use]
    pub fn map_id(&self, full_on: &[String]) -> String {
        let zones: Vec<_> = self
            .zones
            .iter()
            .map(|(name, zone)| {
                let mut entry = vec![
                    serde_json::json!(name),
                    serde_json::json!(zone.hooks),
                    serde_json::json!(zone.needs),
                    serde_json::json!(zone.safe),
                ];
                // only where set, so a map without these keys keeps the id its evidence was recorded under
                if !zone.extra_inputs.is_empty()
                    || zone.requires_periodic.is_some()
                    || zone.max_age_s.is_some()
                {
                    entry.push(serde_json::json!([
                        zone.extra_inputs,
                        zone.requires_periodic,
                        zone.max_age_s
                    ]));
                }
                entry
            })
            .collect();
        let text = serde_json::json!([full_on, zones]).to_string();
        // FNV-1a, 64 bit: tells maps apart, it is no signature
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        format!("{hash:016x}")
    }

    /// The ids of the hooks some zone is about.
    #[must_use]
    pub fn hook_ids(&self) -> BTreeSet<&str> {
        self.zones
            .iter()
            .flat_map(|(name, zone)| {
                if zone.hooks.is_empty() {
                    vec![name.as_str()]
                } else {
                    zone.hooks.iter().map(String::as_str).collect()
                }
            })
            .collect()
    }

    /// Whether `zone` skips hooks (`true`) or only reports them (`false`).
    #[must_use]
    pub fn zone_enforced(&self, zone: &Zone) -> bool {
        match zone.mode {
            Some(ZoneMode::Enforce) => true,
            Some(ZoneMode::Shadow) => false,
            None => self.enforce,
        }
    }

    /// The effective mode (`"enforce"` or `"shadow"`) of each zone, by zone name.
    #[must_use]
    pub fn modes(&self) -> BTreeMap<String, String> {
        self.zones
            .iter()
            .map(|(name, zone)| {
                let mode = if self.zone_enforced(zone) {
                    "enforce"
                } else {
                    "shadow"
                };
                (name.clone(), mode.to_owned())
            })
            .collect()
    }

    /// Whether every zone is in enforce mode (or the global default when there are no zones).
    #[must_use]
    pub fn enforces_all(&self) -> bool {
        if self.zones.is_empty() {
            return self.enforce;
        }
        self.zones.values().all(|zone| self.zone_enforced(zone))
    }

    /// Force every zone into shadow mode without changing the zone map id.
    pub fn force_shadow(&mut self) {
        self.enforce = false;
        for zone in self.zones.values_mut() {
            zone.mode = Some(ZoneMode::Shadow);
        }
    }

    /// The hook ids of enforced zones that no periodic tier backs up: none that covers them blocks a release or a deploy.
    #[must_use]
    pub fn unbacked_enforced(&self, periodic: &BTreeMap<String, Periodic>) -> Vec<&str> {
        let backs = |id: &str| {
            periodic.values().any(|tier| {
                matches!(tier.blocks.as_str(), "release" | "deploy")
                    && (tier.covers.is_empty() || tier.covers.iter().any(|one| one == id))
            })
        };
        let ids: BTreeSet<&str> = self
            .zones
            .iter()
            .filter(|(_, zone)| self.zone_enforced(zone))
            .flat_map(|(name, zone)| {
                if zone.hooks.is_empty() {
                    vec![name.as_str()]
                } else {
                    zone.hooks.iter().map(String::as_str).collect()
                }
            })
            .collect();
        ids.into_iter().filter(|id| !backs(id)).collect()
    }

    /// The zoned hooks that no periodic tier backs up: none that covers them blocks a release or a deploy.
    #[must_use]
    pub fn unbacked(&self, periodic: &BTreeMap<String, Periodic>) -> Vec<&str> {
        let backs = |id: &str| {
            periodic.values().any(|tier| {
                matches!(tier.blocks.as_str(), "release" | "deploy")
                    && (tier.covers.is_empty() || tier.covers.iter().any(|one| one == id))
            })
        };
        self.hook_ids()
            .into_iter()
            .filter(|id| !backs(id))
            .collect()
    }
}

/// `full-on`, the zones, `narrow.cargo` and `narrow.mode == "enforce"`.
type Select = (Vec<String>, Zones, Vec<String>, bool);

pub(super) fn select(value: &Value) -> Result<Select, FlowError> {
    let row = table(value, "select", &SELECT_KEYS)?;
    let full_on = patterns(row, "full-on", "select")?;
    choice(row, "unmapped", "select", &["run"])?;
    let mode = choice(row, "mode", "select", &["shadow", "enforce"])?;
    let mut zones = BTreeMap::new();
    if let Some(value) = row.get("zones") {
        for (name, raw) in named(value, "select.zones")? {
            zones.insert(name.clone(), zone(raw, &format!("select.zones.{name}"))?);
        }
    }
    let enforce = mode.as_deref() == Some("enforce");
    let (narrow, narrow_enforce) = match row.get("narrow") {
        None => (Vec::new(), false),
        Some(value) => {
            let narrow = table(value, "select.narrow", &NARROW_KEYS)?;
            let narrow_mode = choice(narrow, "mode", "select.narrow", &["shadow", "enforce"])?;
            (
                strings(narrow.get("cargo"), "select.narrow.cargo")?,
                narrow_mode.as_deref() == Some("enforce"),
            )
        }
    };
    Ok((full_on, Zones { enforce, zones }, narrow, narrow_enforce))
}

fn zone(value: &Value, name: &str) -> Result<Zone, FlowError> {
    let row = table(value, name, &ZONE_KEYS)?;
    let needs = patterns(row, "needs", name)?;
    if needs.is_empty() {
        return invalid(format!("{name}.needs must name at least one pattern"));
    }
    let mode = match choice(row, "mode", name, &["shadow", "enforce"])?.as_deref() {
        Some("shadow") => Some(ZoneMode::Shadow),
        Some("enforce") => Some(ZoneMode::Enforce),
        _ => None,
    };
    let requires_periodic = match row.get("requires-periodic") {
        None => None,
        Some(value) => {
            text(value, &format!("{name}.requires-periodic"))?;
            value.as_str().map(str::to_owned)
        }
    };
    let max_age_s = match row.get("max-age") {
        None => None,
        Some(value) => {
            if requires_periodic.is_none() {
                return invalid(format!("{name}.max-age requires {name}.requires-periodic"));
            }
            Some(seconds(Some(value), &format!("{name}.max-age"))?)
        }
    };
    Ok(Zone {
        hooks: strings(row.get("hooks"), &format!("{name}.hooks"))?,
        needs,
        safe: patterns(row, "safe", name)?,
        mode,
        requires_periodic,
        max_age_s,
        extra_inputs: patterns(row, "extra-inputs", name)?,
    })
}

pub(super) fn periodic(value: &Value) -> Result<BTreeMap<String, Periodic>, FlowError> {
    let mut found = BTreeMap::new();
    for (tier, raw) in named(value, "periodic")? {
        let name = format!("periodic.{tier}");
        let row = table(raw, &name, &PERIODIC_KEYS)?;
        for key in ["command", "cadence", "max-age", "blocks"] {
            if !row.contains_key(key) {
                return invalid(format!("{name}: {key} is required"));
            }
        }
        if let Some(value) = row.get("command") {
            text(value, &format!("{name}.command"))?;
        }
        let covers = match row.get("covers") {
            None => Vec::new(),
            Some(Value::String(all)) if all == "all" => Vec::new(),
            other => strings(other, &format!("{name}.covers"))?,
        };
        let command = row.get("command").and_then(Value::as_str);
        found.insert(
            tier.clone(),
            Periodic {
                command: command.unwrap_or_default().to_owned(),
                cadence: choice(row, "cadence", &name, &CADENCES)?.unwrap_or_default(),
                max_age_s: seconds(row.get("max-age"), &format!("{name}.max-age"))?,
                blocks: choice(row, "blocks", &name, &BLOCKS)?.unwrap_or_default(),
                covers,
            },
        );
    }
    Ok(found)
}

/// A table whose keys are names the owner chose.
fn named<'a>(value: &'a Value, name: &str) -> Result<&'a Table, FlowError> {
    let Value::Table(found) = value else {
        return invalid(format!("{name} must be a table"));
    };
    if found.keys().any(|key| key.trim().is_empty()) {
        return invalid(format!("{name}: a name must not be blank"));
    }
    Ok(found)
}

fn strings(value: Option<&Value>, name: &str) -> Result<Vec<String>, FlowError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Value::Array(rows) = value else {
        return invalid(format!("{name} must be a list of strings"));
    };
    (1_usize..)
        .zip(rows)
        .map(|(index, row)| {
            text(row, &format!("{name} {index}"))?;
            Ok(row.as_str().unwrap_or_default().to_owned())
        })
        .collect()
}

/// A list of regexes; one this engine cannot be trusted with is refused.
fn patterns(row: &Table, key: &str, table: &str) -> Result<Vec<String>, FlowError> {
    let name = format!("{table}.{key}");
    if row.get(key).is_some_and(|value| !value.is_array()) {
        return invalid(format!("{name} must be a list of patterns"));
    }
    let found = strings(row.get(key), &name)?;
    for (index, source) in (1_usize..).zip(&found) {
        if pattern(source).is_err() {
            return invalid(format!("{name} {index} is not a valid regex: {source}"));
        }
    }
    Ok(found)
}

fn choice(
    row: &Table,
    key: &str,
    name: &str,
    allowed: &[&str],
) -> Result<Option<String>, FlowError> {
    match row.get(key) {
        None => Ok(None),
        Some(Value::String(found)) if allowed.contains(&found.as_str()) => Ok(Some(found.clone())),
        Some(_) => invalid(format!(
            "{name}: {key} must be one of {}",
            allowed.join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use crate::flow::{FlowError, parse};

    #[test]
    fn a_wrong_zone_or_periodic_tier_is_refused_with_its_line() {
        let cases = [
            (
                "[select]\nfull-on = [\"(\"]",
                "select.full-on 1 is not a valid regex: (",
            ),
            (
                "[select]\nunmapped = \"skip\"",
                "select: unmapped must be one of run",
            ),
            (
                "[select]\nmode = \"on\"",
                "select: mode must be one of shadow, enforce",
            ),
            ("[select]\nzones = 1", "select.zones must be a table"),
            (
                "[select.narrow]\npytest = []",
                "select.narrow has unknown keys: pytest",
            ),
            (
                "[select.narrow]\nmode = \"on\"",
                "select.narrow: mode must be one of shadow, enforce",
            ),
            (
                "[select.narrow]\ncargo = \"a\"",
                "select.narrow.cargo must be a list of strings",
            ),
            (
                "[select.zones.rust]\nsafe = []",
                "select.zones.rust.needs must name at least one pattern",
            ),
            (
                "[select.zones.rust]\nneeds = [\"a\"]\nother = 1",
                "select.zones.rust has unknown keys: other",
            ),
            ("periodic = 1", "periodic must be a table"),
            (
                "[periodic.weekly]\ncommand = \"x\"",
                "periodic.weekly: cadence is required",
            ),
            (
                "[periodic.weekly]\ncommand = \"x\"\ncadence = \"hourly\"\nmax-age = 1\nblocks = \"release\"",
                "periodic.weekly: cadence must be one of merge, daily, weekly, monthly",
            ),
            (
                "[periodic.weekly]\ncommand = \"x\"\ncadence = \"weekly\"\nmax-age = 0\nblocks = \"release\"",
                "periodic.weekly.max-age must be a positive number of seconds",
            ),
            (
                "[periodic.weekly]\ncommand = \"x\"\ncadence = \"weekly\"\nmax-age = 1\nblocks = \"all\"",
                "periodic.weekly: blocks must be one of release, deploy, nothing",
            ),
        ];
        for (content, why) in cases {
            assert_eq!(
                parse(&format!("kind = \"tool\"\n{content}")),
                Err(FlowError::Invalid(why.to_owned())),
                "{content}"
            );
        }
    }

    #[test]
    fn narrow_mode_defaults_to_shadow_and_accepts_enforce() {
        let default = parse("kind = \"tool\"\n[select.narrow]\ncargo = [\"test\"]\n").unwrap();
        assert!(!default.narrow_enforce);
        let shadow =
            parse("kind = \"tool\"\n[select.narrow]\ncargo = [\"test\"]\nmode = \"shadow\"\n")
                .unwrap();
        assert!(!shadow.narrow_enforce);
        let enforce =
            parse("kind = \"tool\"\n[select.narrow]\ncargo = [\"test\"]\nmode = \"enforce\"\n")
                .unwrap();
        assert!(enforce.narrow_enforce);
    }

    #[test]
    fn per_zone_mode_periodic_and_extra_inputs_are_parsed_and_validated() {
        let file = parse(
            "kind = \"tool\"\n[select]\nmode = \"shadow\"\n\
             [select.zones.web]\nneeds = [\"^web/\"]\nmode = \"enforce\"\n\
             requires-periodic = \"nightly\"\nmax-age = 129600\n\
             extra-inputs = [\"^shared/\"]\n\
             [select.zones.docs]\nneeds = [\"^docs/\"]\n",
        )
        .unwrap();
        let web = &file.zones.zones["web"];
        let docs = &file.zones.zones["docs"];
        assert!(file.zones.zone_enforced(web));
        assert!(!file.zones.zone_enforced(docs));
        assert!(!file.zones.enforces_all());
        assert_eq!(web.requires_periodic.as_deref(), Some("nightly"));
        assert_eq!(web.max_age_s, Some(129_600.0));
        assert_eq!(web.extra_inputs, ["^shared/"]);
        assert_eq!(
            parse("kind = \"tool\"\n[select.zones.web]\nneeds = [\"^web/\"]\nmode = \"bad\"\n"),
            Err(FlowError::Invalid(
                "select.zones.web: mode must be one of shadow, enforce".to_owned()
            ))
        );
        assert_eq!(
            parse("kind = \"tool\"\n[select.zones.web]\nneeds = [\"^web/\"]\nmax-age = 60\n"),
            Err(FlowError::Invalid(
                "select.zones.web.max-age requires select.zones.web.requires-periodic".to_owned()
            ))
        );
        assert_eq!(
            parse(
                "kind = \"tool\"\n[select.zones.web]\nneeds = [\"^web/\"]\nextra-inputs = [\"(\"]\n"
            ),
            Err(FlowError::Invalid(
                "select.zones.web.extra-inputs 1 is not a valid regex: (".to_owned()
            ))
        );
    }
}
