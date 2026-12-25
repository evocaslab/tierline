//! The time limit of a tier: an override, else the repo's budget, else the built-in default.

use crate::flow::{BUDGETS, FlowFile};

/// A run over this many times its limit is stopped.
pub const KILL_FACTOR: f64 = 2.0;

/// With `load-fair`, a run is stopped at this many times its limit in wall time, whatever the load.
pub const STUCK_FACTOR: f64 = 8.0;

/// The least a wall second counts for with `load-fair`: with it, [`KILL_FACTOR`] counted limits are never more
/// than [`STUCK_FACTOR`] limits of wall time.
pub const FAIR_FLOOR: f64 = KILL_FACTOR / STUCK_FACTOR;

/// How many seconds one wall second counts for with `load-fair`: `(cpus / load)^2` and at least [`FAIR_FLOOR`] on a
/// machine whose load is above its CPU count, else 1.
#[must_use]
pub fn fair_share(load: f64, cpus: f64) -> f64 {
    if cpus > 0.0 && load > cpus {
        (cpus / load).powi(2).max(FAIR_FLOOR)
    } else {
        1.0
    }
}

/// Where a limit comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The built-in default.
    Default,
    /// `[budgets]` of `dev-flow.toml`.
    Budget,
    /// `[[override]]` of `dev-flow.toml`.
    Override,
}

impl Source {
    /// The name printed in `--json` output and messages.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "built-in default",
            Self::Budget => "dev-flow.toml [budgets]",
            Self::Override => "dev-flow.toml [[override]]",
        }
    }
}

/// Why no limit can be given.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LimitError {
    /// The tier has no time limit.
    #[error("unknown tier `{0}` (one of commit, landing, release, nightly, or T0, T2)")]
    Tier(String),
    /// A budget looser than the built-in default.
    #[error(
        "dev-flow.toml: budgets.{name} = {seconds} is looser than the shared {shared} s: use [[override]] with a \
         reason"
    )]
    Looser {
        /// The budget name.
        name: String,
        /// The seconds in the file.
        seconds: f64,
        /// The built-in default.
        shared: f64,
    },
}

/// The built-in limit of a budget name, in seconds.
fn default_of(name: &str) -> f64 {
    match name {
        "commit" => 15.0,
        "landing" => 180.0,
        "release" => 1800.0,
        _ => 7200.0,
    }
}

/// The budget name of a tier written as a name or as `T0` / `T2`.
///
/// # Errors
///
/// [`LimitError::Tier`] for a tier without a time limit.
pub fn name_of(tier: &str) -> Result<&'static str, LimitError> {
    let wanted = match tier {
        "T0" => "commit",
        "T2" => "landing",
        other => other,
    };
    BUDGETS
        .into_iter()
        .find(|name| *name == wanted)
        .ok_or_else(|| LimitError::Tier(tier.to_owned()))
}

/// The limit of a budget name for a repo, `flow` being its `dev-flow.toml` if it has one.
///
/// # Errors
///
/// [`LimitError::Looser`] when any budget of the file is above its built-in default.
pub fn limit(name: &'static str, flow: Option<&FlowFile>) -> Result<(f64, Source), LimitError> {
    let Some(flow) = flow else {
        return Ok((default_of(name), Source::Default));
    };
    for (key, &seconds) in &flow.budgets {
        let shared = default_of(key);
        if seconds > shared {
            return Err(LimitError::Looser {
                name: key.clone(),
                seconds,
                shared,
            });
        }
    }
    Ok(flow
        .overrides
        .get(name)
        .map(|&seconds| (seconds, Source::Override))
        .or_else(|| {
            flow.budgets
                .get(name)
                .map(|&seconds| (seconds, Source::Budget))
        })
        .unwrap_or_else(|| (default_of(name), Source::Default)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::parse;
    use rstest::rstest;

    #[test]
    fn override_beats_budget_beats_default() {
        let file = parse(
            "kind = \"tool\"\n[budgets]\ncommit = 10\nlanding = 100\n\
             [[override]]\ntier = \"landing\"\nlimit = 900\nreason = \"r\"\n",
        )
        .unwrap();
        assert_eq!(limit("commit", Some(&file)), Ok((10.0, Source::Budget)));
        assert_eq!(limit("landing", Some(&file)), Ok((900.0, Source::Override)));
        assert_eq!(limit("release", Some(&file)), Ok((1800.0, Source::Default)));
        assert_eq!(limit("nightly", None), Ok((7200.0, Source::Default)));
    }

    #[test]
    fn a_looser_budget_is_refused() {
        let file = parse("kind = \"tool\"\n[budgets]\ncommit = 20\n").unwrap();
        let why = limit("landing", Some(&file)).unwrap_err().to_string();
        assert_eq!(
            why,
            "dev-flow.toml: budgets.commit = 20 is looser than the shared 15 s: use [[override]] with a reason"
        );
    }

    #[rstest]
    #[case::idle(0.0, 32.0, 1.0)]
    #[case::one_per_cpu(32.0, 32.0, 1.0)]
    #[case::quarter_over(40.0, 32.0, 0.64)]
    #[case::half_over(48.0, 32.0, 4.0 / 9.0)]
    #[case::twice_the_cpus(64.0, 32.0, 0.25)]
    #[case::far_over(500.0, 32.0, 0.25)]
    #[case::infinite_load(f64::INFINITY, 32.0, 0.25)]
    #[case::load_not_a_number(f64::NAN, 32.0, 1.0)]
    #[case::no_cpus_known(8.0, 0.0, 1.0)]
    fn a_loaded_second_counts_for_less_down_to_the_floor(
        #[case] load: f64,
        #[case] cpus: f64,
        #[case] share: f64,
    ) {
        let got = fair_share(load, cpus);
        assert!((got - share).abs() < 1e-9, "{load} on {cpus}: {got}");
    }

    #[test]
    fn the_kill_factor_and_the_floor_give_the_stuck_factor() {
        assert!((KILL_FACTOR / FAIR_FLOOR - STUCK_FACTOR).abs() < 1e-9);
    }

    #[test]
    fn tiers_without_a_limit_are_refused() {
        assert_eq!(name_of("T0"), Ok("commit"));
        assert_eq!(name_of("T2"), Ok("landing"));
        assert_eq!(name_of("nightly"), Ok("nightly"));
        name_of("T1").unwrap_err();
    }
}
