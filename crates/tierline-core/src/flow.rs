//! Read and validate a repo's `dev-flow.toml`.
//!
//! A file that is there but wrong is refused with a one-line message: a caller never falls back to the built-in
//! values because of it.

mod gate;
mod zones;

use std::collections::BTreeMap;

use serde::Serialize;
use toml::{Table, Value};

pub(crate) use gate::glob_to_regex;
pub use gate::{Gate, GateScope};
pub use zones::{
    DEFAULT_ZONE_FILE, Periodic, ZONE_PREFIX, Zone, ZoneDef, ZoneFile, ZoneMode, Zones, zone_ref,
};

/// The file name at the repo root.
pub const FILE: &str = "dev-flow.toml";
/// The repo kinds, in the order messages list them.
pub const KINDS: [&str; 8] = [
    "desktop-app",
    "library",
    "tool",
    "bot",
    "client-app",
    "static-site",
    "web-app",
    "notes",
];
/// The names of the `[budgets]` keys.
pub const BUDGETS: [&str; 4] = ["commit", "landing", "release", "nightly"];

const TIERS: [&str; 5] = ["T0", "T1", "T2", "T3", "T4"];
const KEYS: [&str; 16] = [
    "kind",
    "tool",
    "tiers",
    "budgets",
    "override",
    "prepare",
    "offline",
    "placement",
    "diagram",
    "load-fair",
    "select",
    "periodic",
    "run",
    "gate",
    "check",
    "fix",
];
const OVERRIDE_KEYS: [&str; 3] = ["tier", "limit", "reason"];
const PLACEMENT_KEYS: [&str; 3] = ["needs-merged-tree", "scope", "cacheable-by"];
const DIAGRAM_KEYS: [&str; 1] = ["current-by"];
const RUN_KEYS: [&str; 1] = ["locks"];
const CHECK_KEYS: [&str; 2] = ["originals", "skip"];
const SKIP_KEYS: [&str; 3] = ["rule", "reason", "added"];
const SCOPES: [&str; 2] = ["changed-files", "all"];
const CACHEABLE_BY: [&str; 2] = ["tree", "none"];

/// Why a `dev-flow.toml` is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FlowError {
    /// The text is not TOML (or the file cannot be read).
    #[error("dev-flow.toml cannot be read: {0}")]
    Unreadable(String),
    /// The text is TOML but not a valid `dev-flow.toml`.
    #[error("dev-flow.toml: {0}")]
    Invalid(String),
}

/// A valid `dev-flow.toml`. Budgets and overrides are seconds by budget name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlowFile {
    /// The repo kind.
    pub kind: String,
    /// The pinned version of this tool, `""` when none.
    pub tool: String,
    /// The `[tiers]` table (`T0`..`T4`).
    pub tiers: BTreeMap<String, String>,
    /// The `[budgets]` table.
    pub budgets: BTreeMap<String, f64>,
    /// The `[[override]]` limits.
    pub overrides: BTreeMap<String, f64>,
    /// The id of the hook that proves the model current (`[diagram] current-by`), `""` when none.
    pub diagram_current_by: String,
    /// `offline`: commit and landing checks download nothing; `false` when not declared.
    pub offline: bool,
    /// `load-fair`: `time` counts a second of a loaded machine for less; `false` when not declared.
    pub load_fair: bool,
    /// The `prepare` command lines, in file order.
    pub prepare: Vec<String>,
    /// The `[placement."<action>"]` rows by action name.
    pub placement: BTreeMap<String, Placement>,
    /// `[select] full-on`: patterns of paths whose change runs every hook.
    pub full_on: Vec<String>,
    /// `[select] mode` and `zones`.
    pub zones: Zones,
    /// `[select.narrow] cargo`: the hooks to narrow to workspace packages.
    pub narrow: Vec<String>,
    /// `[select.narrow] mode = "enforce"`: `select` emits narrowed package commands; the default (`"shadow"`) keeps whole-workspace commands.
    pub narrow_enforce: bool,
    /// The `[periodic.<name>]` tiers by name.
    pub periodic: BTreeMap<String, Periodic>,
    /// `[run.locks]`: named groups of hook ids that never run side by side.
    pub locks: BTreeMap<String, Vec<String>>,
    /// `[gate]` declarative path-scoped gate profiles.
    pub gate: Gate,
    /// `[check]` settings (`skip`, `originals`).
    pub check: Check,
    /// `[fix]`: per-tier safe autofix commands (`tier -> [cmd, ...]`), run before tier checks under `run --fix`.
    pub fix: BTreeMap<String, Vec<String>>,
}

impl FlowFile {
    /// Declared safe autofix commands for `tier`, checking both `T0`..`T4` and their canonical names.
    #[must_use]
    pub fn fix_commands(&self, tier: &str) -> &[String] {
        if let Some(cmds) = self.fix.get(tier) {
            return cmds;
        }
        let alias = match tier {
            "T0" => Some("commit"),
            "T1" => Some("push"),
            "T2" => Some("landing"),
            "T3" => Some("after-merge"),
            "T4" => Some("nightly"),
            "commit" => Some("T0"),
            "push" => Some("T1"),
            "landing" => Some("T2"),
            "after-merge" => Some("T3"),
            "nightly" => Some("T4"),
            _ => None,
        };
        alias
            .and_then(|name| self.fix.get(name))
            .map_or(&[], Vec::as_slice)
    }
}

/// `[check]` of `dev-flow.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    /// Rules to leave out (`[check] skip`), each of one of [`crate::check::RULES`], with its reason.
    pub skip: Vec<crate::check::Skip>,
    /// Replaced scripts whose original this repo holds (`[check] originals`): `no-vendored` does not call them copies.
    pub originals: Vec<String>,
}

/// One `[placement."<action>"]` row; a key the row does not set is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Placement {
    /// `needs-merged-tree`.
    #[serde(rename = "needs-merged-tree", skip_serializing_if = "Option::is_none")]
    pub needs_merged_tree: Option<bool>,
    /// `scope`: `changed-files` or `all`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// `cacheable-by`: `tree` or `none`.
    #[serde(rename = "cacheable-by", skip_serializing_if = "Option::is_none")]
    pub cacheable_by: Option<String>,
}

fn invalid<T>(why: impl Into<String>) -> Result<T, FlowError> {
    Err(FlowError::Invalid(flatten(&why.into())))
}

fn flatten(why: &str) -> String {
    why.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn table<'a>(value: &'a Value, name: &str, keys: &[&str]) -> Result<&'a Table, FlowError> {
    let Value::Table(found) = value else {
        return invalid(format!("{name} must be a table"));
    };
    only(found, name, keys)?;
    Ok(found)
}

fn only(found: &Table, name: &str, keys: &[&str]) -> Result<(), FlowError> {
    let mut unknown: Vec<&str> = found
        .keys()
        .map(String::as_str)
        .filter(|key| !keys.contains(key))
        .collect();
    unknown.sort_unstable();
    if unknown.is_empty() {
        Ok(())
    } else {
        invalid(format!("{name} has unknown keys: {}", unknown.join(", ")))
    }
}

fn seconds(value: Option<&Value>, name: &str) -> Result<f64, FlowError> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a number of seconds is far below 2^52"
    )]
    let number = match value {
        Some(Value::Integer(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    };
    match number {
        Some(n) if n.is_finite() && n > 0.0 => Ok(n),
        _ => invalid(format!("{name} must be a positive number of seconds")),
    }
}

fn text(value: &Value, name: &str) -> Result<(), FlowError> {
    match value {
        Value::String(s) if !s.trim().is_empty() => Ok(()),
        _ => invalid(format!("{name} must be a non-empty string")),
    }
}

fn overrides(value: &Value) -> Result<BTreeMap<String, f64>, FlowError> {
    let Value::Array(rows) = value else {
        return invalid("override must be an array of tables ([[override]])");
    };
    let mut found = BTreeMap::new();
    for (index, item) in (1_usize..).zip(rows) {
        let name = format!("override {index}");
        let row = table(item, &name, &OVERRIDE_KEYS)?;
        let Some(tier) = row
            .get("tier")
            .and_then(Value::as_str)
            .filter(|tier| BUDGETS.contains(tier))
        else {
            return invalid(format!(
                "{name}: tier must be one of {}",
                BUDGETS.join(", ")
            ));
        };
        if row
            .get("reason")
            .and_then(Value::as_str)
            .is_none_or(|r| r.trim().is_empty())
        {
            return invalid(format!("{name} ({tier}): refused, it has no reason"));
        }
        if found.contains_key(tier) {
            return invalid(format!("{name}: a second override of {tier}"));
        }
        let limit = seconds(row.get("limit"), &format!("{name} ({tier}): limit"))?;
        found.insert(tier.to_owned(), limit);
    }
    Ok(found)
}

fn diagram(value: &Value) -> Result<String, FlowError> {
    let row = table(value, "diagram", &DIAGRAM_KEYS)?;
    let Some(hook) = row.get("current-by") else {
        return Ok(String::new());
    };
    text(hook, "diagram.current-by")?;
    Ok(hook.as_str().unwrap_or_default().to_owned())
}

fn placement(value: &Value) -> Result<BTreeMap<String, Placement>, FlowError> {
    let Value::Table(actions) = value else {
        return invalid("placement must be a table of actions");
    };
    let mut found = BTreeMap::new();
    for (action, raw) in actions {
        if action.trim().is_empty() {
            return invalid("placement: an action name must not be blank");
        }
        let name = format!("placement.{action}");
        let row = table(raw, &name, &PLACEMENT_KEYS)?;
        if row.get("needs-merged-tree").is_some_and(|v| !v.is_bool()) {
            return invalid(format!("{name}: needs-merged-tree must be true or false"));
        }
        for (key, allowed) in [("scope", SCOPES), ("cacheable-by", CACHEABLE_BY)] {
            if row
                .get(key)
                .is_some_and(|v| v.as_str().is_none_or(|s| !allowed.contains(&s)))
            {
                return invalid(format!(
                    "{name}: {key} must be one of {}",
                    allowed.join(", ")
                ));
            }
        }
        let string = |key: &str| row.get(key).and_then(Value::as_str).map(str::to_owned);
        found.insert(
            action.clone(),
            Placement {
                needs_merged_tree: row.get("needs-merged-tree").and_then(Value::as_bool),
                scope: string("scope"),
                cacheable_by: string("cacheable-by"),
            },
        );
    }
    Ok(found)
}

/// The optional `key` of the file read by `read`, the default when absent.
fn section<T: Default>(
    data: &Table,
    key: &str,
    read: impl FnOnce(&Value) -> Result<T, FlowError>,
) -> Result<T, FlowError> {
    Ok(data.get(key).map(read).transpose()?.unwrap_or_default())
}

/// Parse and validate the file's content.
///
/// # Errors
///
/// [`FlowError`] with a one-line reason for anything the format refuses.
pub fn parse(content: &str) -> Result<FlowFile, FlowError> {
    let data: Table = content
        .parse()
        .map_err(|error: toml::de::Error| FlowError::Unreadable(flatten(&error.to_string())))?;
    only(&data, "the file", &KEYS)?;
    let Some(kind) = data
        .get("kind")
        .and_then(Value::as_str)
        .filter(|k| KINDS.contains(k))
    else {
        return invalid(format!("kind must be one of {}", KINDS.join(", ")));
    };
    let tool = match data.get("tool") {
        None => String::new(),
        Some(Value::String(v)) if is_version(v) => v.clone(),
        Some(_) => return invalid(r#"tool must be a version "X.Y.Z""#),
    };
    let empty = Value::Table(Table::new());
    let tiers = table(data.get("tiers").unwrap_or(&empty), "tiers", &TIERS)?;
    let budget_table = table(data.get("budgets").unwrap_or(&empty), "budgets", &BUDGETS)?;
    for key in ["offline", "load-fair"] {
        if data.get(key).is_some_and(|v| !v.is_bool()) {
            return invalid(format!("{key} must be true or false"));
        }
    }
    let mut parsed_tiers = BTreeMap::new();
    for (name, value) in tiers {
        text(value, &format!("tiers.{name}"))?;
        parsed_tiers.insert(name.clone(), value.as_str().unwrap_or_default().to_owned());
    }
    let mut budgets = BTreeMap::new();
    for (name, value) in budget_table {
        budgets.insert(
            name.clone(),
            seconds(Some(value), &format!("budgets.{name}"))?,
        );
    }
    let overrides = data
        .get("override")
        .map(overrides)
        .transpose()?
        .unwrap_or_default();
    let prepare = data
        .get("prepare")
        .map(prepare_lines)
        .transpose()?
        .unwrap_or_default();
    let placement = data
        .get("placement")
        .map(placement)
        .transpose()?
        .unwrap_or_default();
    let diagram_current_by = data
        .get("diagram")
        .map(diagram)
        .transpose()?
        .unwrap_or_default();
    let (full_on, zones, narrow, narrow_enforce) = data
        .get("select")
        .map(zones::select)
        .transpose()?
        .unwrap_or_default();
    let periodic = data
        .get("periodic")
        .map(zones::periodic)
        .transpose()?
        .unwrap_or_default();
    let locks = data.get("run").map(locks).transpose()?.unwrap_or_default();
    let gate = section(&data, "gate", gate::gate)?;
    let check = section(&data, "check", check_section)?;
    let fix = fix_section(data.get("fix"), &periodic)?;
    Ok(FlowFile {
        tiers: parsed_tiers,
        locks,
        gate,
        check,
        fix,
        full_on,
        zones,
        narrow,
        narrow_enforce,
        periodic,
        kind: kind.to_owned(),
        tool,
        budgets,
        overrides,
        diagram_current_by,
        offline: data
            .get("offline")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        load_fair: data
            .get("load-fair")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        prepare,
        placement,
    })
}

fn prepare_lines(value: &Value) -> Result<Vec<String>, FlowError> {
    let Value::Array(rows) = value else {
        return invalid("prepare must be a list of command lines");
    };
    let mut prepare = Vec::with_capacity(rows.len());
    for (index, row) in (1_usize..).zip(rows) {
        text(row, &format!("prepare {index}"))?;
        prepare.push(row.as_str().unwrap_or_default().to_owned());
    }
    Ok(prepare)
}

fn locks(value: &Value) -> Result<BTreeMap<String, Vec<String>>, FlowError> {
    let Some(groups) = table(value, "run", &RUN_KEYS)?.get("locks") else {
        return Ok(BTreeMap::new());
    };
    let Value::Table(groups) = groups else {
        return invalid("run.locks must be a table");
    };
    let mut found = BTreeMap::new();
    for (name, ids) in groups {
        let ids: Option<Vec<String>> = ids.as_array().and_then(|ids| {
            ids.iter()
                .map(|id| id.as_str().filter(|id| !id.is_empty()).map(str::to_owned))
                .collect()
        });
        match ids {
            Some(ids) if !ids.is_empty() => found.insert(name.clone(), ids),
            _ => return invalid(format!("run.locks.{name} must be a list of hook ids")),
        };
    }
    Ok(found)
}

fn check_section(value: &Value) -> Result<Check, FlowError> {
    let found = table(value, "check", &CHECK_KEYS)?;
    Ok(Check {
        skip: section(found, "skip", skips)?,
        originals: section(found, "originals", originals)?,
    })
}

fn skips(value: &Value) -> Result<Vec<crate::check::Skip>, FlowError> {
    let Value::Array(items) = value else {
        return invalid("check.skip must be a list of rule names or {rule, reason} tables");
    };
    (1_usize..)
        .zip(items)
        .map(|(index, item)| skip_entry(index, item))
        .collect()
}

fn originals(value: &Value) -> Result<Vec<String>, FlowError> {
    let Value::Array(items) = value else {
        return invalid("check.originals must be a list of paths");
    };
    let known = crate::check::replaced_scripts();
    let mut found = Vec::with_capacity(items.len());
    for (index, item) in (1_usize..).zip(items) {
        let Some(path) = item.as_str() else {
            return invalid(format!("check.originals {index} must be a path"));
        };
        if !known.contains(&path) {
            return invalid(format!(
                "check.originals: `{path}` is no replaced script (one of {})",
                known.join(", ")
            ));
        }
        found.push(path.to_owned());
    }
    Ok(found)
}

/// One `check.skip` entry: a rule name, which has no reason, or a `{rule, reason, added}` table.
fn skip_entry(index: usize, item: &Value) -> Result<crate::check::Skip, FlowError> {
    let name = format!("check.skip {index}");
    let (rule, reason, added) = match item {
        Value::String(rule) => (rule.as_str(), None, None),
        Value::Table(_) => {
            let found = table(item, &name, &SKIP_KEYS)?;
            let text = |key: &str| match found.get(key) {
                None => Ok(None),
                Some(Value::String(value)) => Ok(Some(value.as_str())),
                Some(_) => invalid(format!("{name}.{key} must be a string")),
            };
            let Some(rule) = text("rule")? else {
                return invalid(format!("{name} names no rule"));
            };
            (rule, text("reason")?, text("added")?)
        }
        _ => {
            return invalid(format!(
                "{name} must be a rule name or a {{rule, reason}} table"
            ));
        }
    };
    let Some(known) = crate::check::find(rule) else {
        return invalid(format!(
            "check.skip: unknown rule `{rule}` (one of {})",
            crate::check::RULES.join(", ")
        ));
    };
    if added.is_some_and(|day| day.len() != 10 || crate::time::date(day).is_none()) {
        return invalid(format!("{name}.added must be a YYYY-MM-DD date"));
    }
    Ok(crate::check::Skip {
        rule: known.short().to_owned(),
        reason: reason.unwrap_or_default().trim().to_owned(),
        added: added.map(str::to_owned),
    })
}

fn fix_section(
    value: Option<&Value>,
    periodic: &BTreeMap<String, Periodic>,
) -> Result<BTreeMap<String, Vec<String>>, FlowError> {
    let Some(value) = value else {
        return Ok(BTreeMap::new());
    };
    let Value::Table(tiers) = value else {
        return invalid("fix must be a table");
    };
    let mut found = BTreeMap::new();
    for (tier, raw) in tiers {
        let known = TIERS.contains(&tier.as_str())
            || crate::record::TIERS.contains(&tier.as_str())
            || periodic.contains_key(tier);
        if !known {
            return invalid(format!("fix: unknown tier `{tier}`"));
        }
        let Value::Array(rows) = raw else {
            return invalid(format!("fix.{tier} must be a list of command lines"));
        };
        let mut cmds = Vec::with_capacity(rows.len());
        for (index, row) in (1_usize..).zip(rows) {
            text(row, &format!("fix.{tier} {index}"))?;
            cmds.push(row.as_str().unwrap_or_default().to_owned());
        }
        found.insert(tier.clone(), cmds);
    }
    Ok(found)
}

fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn why(content: &str) -> String {
        parse(content).map_or_else(|error| error.to_string(), |_| String::new())
    }

    #[test]
    fn a_full_file_is_read() {
        let file = parse(
            "kind = \"web-app\"\ntool = \"1.2.3\"\noffline = true\nprepare = [\"just x\"]\n\
             [tiers]\nT0 = \"git commit\"\n[budgets]\ncommit = 10\n\
             [[override]]\ntier = \"landing\"\nlimit = 300\nreason = \"slow tests\"\n\
             [diagram]\ncurrent-by = \"model\"\n\
             [placement.lint]\nscope = \"all\"\nneeds-merged-tree = true\ncacheable-by = \"tree\"\n",
        )
        .unwrap();
        assert_eq!(file.kind, "web-app");
        assert_eq!(file.tool, "1.2.3");
        assert_eq!(file.budgets.get("commit"), Some(&10.0));
        assert_eq!(file.overrides.get("landing"), Some(&300.0));
        assert_eq!(file.diagram_current_by, "model");
        assert!(!file.load_fair);
        assert!(
            parse("kind = \"tool\"\nload-fair = true\n")
                .unwrap()
                .load_fair
        );
        let with_check =
            parse("kind = \"tool\"\n[check]\nskip = [\"agents\", \"diagram\"]\n").unwrap();
        let rules: Vec<&str> = with_check.check.skip.iter().map(|s| &*s.rule).collect();
        assert_eq!(rules, ["agents", "diagram"]);
        assert!(with_check.check.skip.iter().all(|s| s.reason.is_empty()));
        let reasoned = parse(
            "kind = \"tool\"\n[check]\nskip = [{ rule = \"dev-flow-ci\", reason = \" r \" }]\n",
        )
        .unwrap();
        assert_eq!(reasoned.check.skip[0].rule, "ci");
        assert_eq!(reasoned.check.skip[0].reason, "r");
        assert_eq!(
            parse("kind = \"tool\"\n[check]\n")
                .unwrap()
                .check
                .skip
                .len(),
            0
        );
        let with_fix = parse(
            "kind = \"tool\"\n[fix]\nT0 = [\"cargo fmt\"]\nlanding = [\"ruff check --fix .\"]\n",
        )
        .unwrap();
        assert_eq!(with_fix.fix_commands("T0"), ["cargo fmt"]);
        assert_eq!(with_fix.fix_commands("commit"), ["cargo fmt"]);
        assert_eq!(with_fix.fix_commands("T2"), ["ruff check --fix ."]);
        assert_eq!(with_fix.fix_commands("landing"), ["ruff check --fix ."]);
        let empty: &[String] = &[];
        assert_eq!(with_fix.fix_commands("release"), empty);
    }

    #[rstest]
    #[case::not_a_table("fix = 1", "fix must be a table")]
    #[case::unknown_tier("[fix]\nbogus = [\"x\"]", "fix: unknown tier `bogus`")]
    #[case::not_a_list("[fix]\nT0 = \"cargo fmt\"", "fix.T0 must be a list of command lines")]
    #[case::empty_line("[fix]\nT0 = [\"\"]", "fix.T0 1 must be a non-empty string")]
    fn wrong_fix_section_is_refused(#[case] content: &str, #[case] expected: &str) {
        let got = why(&format!("kind = \"tool\"\n{content}"));
        assert!(
            got.starts_with("dev-flow.toml: ") && got.contains(expected),
            "{content}: {got}"
        );
    }

    #[rstest]
    #[case::not_a_table("check = 1", "check must be a table")]
    #[case::unknown_key("[check]\nx = 1", "check has unknown keys: x")]
    #[case::skip_not_a_list(
        "[check]\nskip = \"agents\"",
        "check.skip must be a list of rule names or {rule, reason} tables"
    )]
    #[case::skip_not_a_name("[check]\nskip = [1]", "check.skip 1 must be a rule name")]
    #[case::skip_names_no_rule("[check]\nskip = [{}]", "check.skip 1 names no rule")]
    #[case::skip_unknown_key(
        "[check]\nskip = [{ rule = \"ci\", why = \"x\" }]",
        "check.skip 1 has unknown keys: why"
    )]
    #[case::skip_bad_date(
        "[check]\nskip = [{ rule = \"ci\", added = \"soon\" }]",
        "check.skip 1.added must be a YYYY-MM-DD date"
    )]
    #[case::skip_unknown_rule("[check]\nskip = [\"bogus\"]", "check.skip: unknown rule `bogus`")]
    #[case::originals_not_a_list(
        "[check]\noriginals = \"scripts/needs.py\"",
        "check.originals must be a list of paths"
    )]
    #[case::original_not_a_path("[check]\noriginals = [1]", "check.originals 1 must be a path")]
    #[case::original_not_known(
        "[check]\noriginals = [\"scripts/other.sh\"]",
        "check.originals: `scripts/other.sh` is no replaced script (one of scripts/needs.py, "
    )]
    fn wrong_check_section_is_refused(#[case] content: &str, #[case] expected: &str) {
        let got = why(&format!("kind = \"tool\"\n{content}"));
        assert!(
            got.starts_with("dev-flow.toml: ") && got.contains(expected),
            "{content}: {got}"
        );
    }

    #[rstest]
    #[case::unknown_keys("a = 1\nb = 2", "the file has unknown keys: a, b")]
    #[case::no_kind("", "kind must be one of desktop-app, library")]
    #[case::unknown_kind("kind = \"app\"", "kind must be one of")]
    fn a_wrong_top_level_is_refused_with_its_line(#[case] content: &str, #[case] expected: &str) {
        assert!(
            why(content).contains(expected),
            "{content}: {}",
            why(content)
        );
    }

    #[rstest]
    #[case::tool_not_a_version("tool = \"1.0\"", "tool must be a version \"X.Y.Z\"")]
    #[case::tiers_not_a_table("tiers = 1", "tiers must be a table")]
    #[case::unknown_tier("[tiers]\nT9 = \"x\"", "tiers has unknown keys: T9")]
    #[case::unknown_budget("[budgets]\nx = 1", "budgets has unknown keys: x")]
    #[case::offline_not_bool("offline = 1", "offline must be true or false")]
    #[case::load_fair_not_bool("load-fair = 1", "load-fair must be true or false")]
    #[case::blank_tier("[tiers]\nT0 = \" \"", "tiers.T0 must be a non-empty string")]
    #[case::budget_not_a_number(
        "[budgets]\ncommit = true",
        "budgets.commit must be a positive number of seconds"
    )]
    #[case::budget_infinite("[budgets]\ncommit = inf", "budgets.commit must be a positive number")]
    #[case::override_not_an_array("override = 1", "override must be an array of tables")]
    #[case::override_not_a_table("override = [1]", "override 1 must be a table")]
    #[case::override_unknown_key("[[override]]\nx = 1", "override 1 has unknown keys: x")]
    #[case::override_unknown_tier(
        "[[override]]\ntier = \"T0\"",
        "override 1: tier must be one of commit"
    )]
    #[case::override_without_reason(
        "[[override]]\ntier = \"commit\"\nlimit = 1",
        "override 1 (commit): refused, it has no reason"
    )]
    #[case::override_without_limit(
        "[[override]]\ntier = \"commit\"\nreason = \"r\"",
        "override 1 (commit): limit must be a positive number"
    )]
    #[case::override_twice(
        "[[override]]\ntier=\"commit\"\nlimit=1\nreason=\"r\"\n[[override]]\ntier=\"commit\"\nlimit=2\nreason=\"r\"",
        "override 2: a second override of commit"
    )]
    #[case::prepare_not_a_list("prepare = \"x\"", "prepare must be a list of command lines")]
    #[case::diagram_not_a_table("diagram = 1", "diagram must be a table")]
    #[case::select_not_a_table("select = 1", "select must be a table")]
    #[case::select_unknown_key("[select]\nx = 1", "select has unknown keys: x")]
    #[case::full_on_not_a_list(
        "[select]\nfull-on = \"a\"",
        "select.full-on must be a list of patterns"
    )]
    #[case::full_on_not_a_string(
        "[select]\nfull-on = [1]",
        "select.full-on 1 must be a non-empty string"
    )]
    #[case::diagram_unknown_key("[diagram]\nage = 1", "diagram has unknown keys: age")]
    #[case::run_unknown_key("[run]\nshards = 2", "run has unknown keys: shards")]
    #[case::lock_without_hooks(
        "[run.locks]\ncargo = []",
        "run.locks.cargo must be a list of hook ids"
    )]
    #[case::blank_current_by(
        "[diagram]\ncurrent-by = \" \"",
        "diagram.current-by must be a non-empty string"
    )]
    #[case::blank_prepare_line("prepare = [\"\"]", "prepare 1 must be a non-empty string")]
    #[case::placement_not_a_table("placement = 1", "placement must be a table of actions")]
    #[case::blank_action_name("[placement.\" \"]", "placement: an action name must not be blank")]
    #[case::placement_unknown_key(
        "[placement.lint]\nspeed = 1",
        "placement.lint has unknown keys: speed"
    )]
    #[case::unknown_scope(
        "[placement.lint]\nscope = \"some\"",
        "placement.lint: scope must be one of changed-files, all"
    )]
    #[case::merged_tree_not_bool(
        "[placement.lint]\nneeds-merged-tree = \"yes\"",
        "needs-merged-tree must be true or false"
    )]
    #[case::unknown_cacheable_by(
        "[placement.lint]\ncacheable-by = 1",
        "cacheable-by must be one of tree, none"
    )]
    fn each_wrong_shape_is_refused_with_its_line(#[case] content: &str, #[case] expected: &str) {
        let got = why(&format!("kind = \"tool\"\n{content}"));
        assert!(
            got.starts_with("dev-flow.toml: ") && got.contains(expected),
            "{content}: {got}"
        );
    }

    #[test]
    fn broken_toml_is_unreadable_on_one_line() {
        let got = why("kind =");
        assert!(got.starts_with("dev-flow.toml cannot be read: "), "{got}");
        assert!(!got.contains('\n'));
    }
}
