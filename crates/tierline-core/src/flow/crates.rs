//! `[crates]`: the limits of `tierline crates`.

use std::collections::BTreeMap;

use toml::{Table, Value};

use super::{FlowError, invalid, table};

const KEYS: [&str; 4] = [
    "max-src-lines",
    "max-test-binaries",
    "max-cycle-modules",
    "limit",
];
const LIMIT_KEYS: [&str; 4] = [
    "max-src-lines",
    "max-test-binaries",
    "max-cycle-modules",
    "reason",
];

/// Limits of a package; `None` leaves the built-in one (no limit on cycles).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_field_names,
    reason = "the fields are named as the keys of [crates]"
)]
pub struct CrateLimits {
    /// `max-src-lines`.
    pub max_src_lines: Option<u64>,
    /// `max-test-binaries`.
    pub max_test_binaries: Option<u64>,
    /// `max-cycle-modules`: the most modules that may use each other; 1 refuses any cycle.
    pub max_cycle_modules: Option<u64>,
}

fn count(row: &Table, key: &str, name: &str) -> Result<Option<u64>, FlowError> {
    match row.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_integer()
            .and_then(|n| u64::try_from(n).ok())
            .map_or_else(
                || invalid(format!("{name}: {key} must be a number, 0 or more")),
                |n| Ok(Some(n)),
            ),
    }
}

fn limits(row: &Table, name: &str) -> Result<CrateLimits, FlowError> {
    Ok(CrateLimits {
        max_src_lines: count(row, "max-src-lines", name)?,
        max_test_binaries: count(row, "max-test-binaries", name)?,
        max_cycle_modules: count(row, "max-cycle-modules", name)?,
    })
}

/// The section: the limits of every package, and of the named ones.
pub(super) fn crates(
    value: &Value,
) -> Result<(CrateLimits, BTreeMap<String, CrateLimits>), FlowError> {
    let section = table(value, "crates", &KEYS)?;
    let all = limits(section, "crates")?;
    let mut package = BTreeMap::new();
    if let Some(rows) = section.get("limit") {
        let Value::Table(rows) = rows else {
            return invalid("crates.limit must be a table of packages");
        };
        for (name, raw) in rows {
            let at = format!("crates.limit.{name}");
            let row = table(raw, &at, &LIMIT_KEYS)?;
            if row
                .get("reason")
                .and_then(Value::as_str)
                .is_none_or(|reason| reason.trim().is_empty())
            {
                return invalid(format!("{at}: refused, it has no reason"));
            }
            package.insert(name.clone(), limits(row, &at)?);
        }
    }
    Ok((all, package))
}
