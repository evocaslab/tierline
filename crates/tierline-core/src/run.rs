//! The plan of `tierline run`: one call of the hook runner for each hook a selection names.

use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroUsize};

use serde::Serialize;

use crate::order::Ranking;
use crate::select::{self, Mode, Runner, Selection, Staged};
use crate::shard::{self, Times};

/// The stages of a whole gate: a run that leaves out one of their hooks defers it.
pub const GATE_STAGES: [&str; 2] = ["pre-commit", "pre-push"];

/// The variable that gives a narrowed hook its `--package` arguments, separated by spaces.
pub const PACKAGES_VARIABLE: &str = "TIERLINE_PACKAGES";

/// One call of the hook runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// The hook id; `None` when the config does not name the hooks and the call runs a whole stage.
    pub hook: Option<String>,
    /// The stage of the call.
    pub stage: String,
    /// The argument vector.
    pub command: Vec<String>,
    /// The `--package` arguments of a narrowed hook, given in [`PACKAGES_VARIABLE`]; empty for a whole run.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<String>,
}

impl Plan {
    /// Put the calls in fail-first order, across the stages. Calls of a whole stage keep their place.
    pub fn fail_first(&mut self, ranking: &Ranking) {
        if self.steps.iter().all(|step| step.hook.is_some()) {
            ranking.sort(&mut self.steps, |step| {
                step.hook.as_deref().unwrap_or_default()
            });
        }
    }
}

/// What a selection is run as.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// The calls, stage by stage in the asked order, the hooks of a stage in config order.
    pub steps: Vec<Step>,
    /// The hooks of the gate that no step runs, or runs only in part; `None` when that cannot be told.
    pub deferred: Option<Vec<String>>,
}

/// The calls that run `selection`. A selection of a config that does not name its hooks is run as `selection` says,
/// one call for a stage.
#[must_use]
pub fn plan(
    selection: &Selection,
    config: Option<&str>,
    files: &[String],
    stages: &[&str],
    runner: Runner,
) -> Plan {
    let Ok(hooks) = select::staged(config, files, stages) else {
        return whole_stages(selection, stages);
    };
    let picked = |hook: &&Staged<'_>| {
        selection.mode == Mode::Full
            || selection
                .selected
                .iter()
                .chain(&selection.unknown)
                .any(|found| found.id == hook.id)
    };
    let mut steps = Vec::new();
    for &stage in stages {
        for hook in hooks.iter().filter(picked) {
            if hook.stages.contains(&stage) {
                steps.extend(
                    select::commands(runner, &[stage], &[(&hook.id, stage)])
                        .into_iter()
                        .map(|command| Step {
                            hook: Some(hook.id.clone()),
                            stage: stage.to_owned(),
                            command,
                            packages: selection
                                .narrowed
                                .iter()
                                .find(|narrowed| narrowed.id == hook.id)
                                .map_or_else(Vec::new, |narrowed| narrowed.args.clone()),
                        }),
                );
            }
        }
    }
    let deferred = select::staged(config, files, &GATE_STAGES).ok().map(|all| {
        all.into_iter()
            .map(|hook| hook.id)
            .filter(|id| {
                !steps.iter().any(|step| {
                    step.hook.as_deref() == Some(id.as_str()) && step.packages.is_empty()
                })
            })
            .collect()
    });
    Plan { steps, deferred }
}

/// The calls of a selection whose hooks cannot be named; it defers nothing only when both stages of the gate run.
fn whole_stages(selection: &Selection, stages: &[&str]) -> Plan {
    let steps = selection
        .command
        .iter()
        .map(|command| {
            let stage = command
                .iter()
                .position(|word| word == "--hook-stage")
                .and_then(|at| command.get(at + 1))
                .map_or("pre-commit", String::as_str);
            Step {
                hook: None,
                stage: stage.to_owned(),
                command: command.clone(),
                packages: Vec::new(),
            }
        })
        .collect();
    let whole = selection.mode == Mode::Full && GATE_STAGES.iter().all(|s| stages.contains(s));
    Plan {
        steps,
        deferred: whole.then(Vec::new),
    }
}

/// What the calls of a plan are split by.
#[derive(Debug)]
pub struct Sharding<'a> {
    /// The measured times.
    pub times: &'a Times,
    /// The number of shards; without it the fewest that meet the budget.
    pub shards: Option<NonZeroUsize>,
    /// The seconds the run may take.
    pub budget_s: Option<f64>,
    /// The cores of this machine.
    pub cores: NonZeroU32,
    /// Named groups of hook ids that go to one shard.
    pub locks: &'a BTreeMap<String, Vec<String>>,
}

/// The calls of one shard, in the order of the plan.
#[derive(Debug, PartialEq, Serialize)]
pub struct Lane {
    /// The hook ids.
    pub hooks: Vec<String>,
    /// The seconds it should take; `None` when nothing is measured.
    pub predicted_s: Option<f64>,
    /// The calls.
    #[serde(skip)]
    pub steps: Vec<Step>,
}

/// Split the calls of `plan` into shards that may run side by side.
///
/// # Errors
/// The config does not name the hooks of the plan.
pub fn lanes(
    plan: &Plan,
    config: Option<&str>,
    files: &[String],
    stages: &[&str],
    runner: Runner,
    sharding: &Sharding<'_>,
) -> Result<Vec<Lane>, String> {
    let planned = |id: &str| {
        plan.steps
            .iter()
            .any(|step| step.hook.as_deref() == Some(id))
    };
    let deferred: Vec<String> = select::staged(config, files, stages)?
        .into_iter()
        .map(|hook| hook.id)
        .filter(|id| !planned(id))
        .collect();
    let split = shard::shard(&shard::Request {
        config,
        files,
        times: sharding.times,
        shards: sharding.shards,
        budget_s: sharding.budget_s,
        cores: sharding.cores,
        stages,
        runner,
        deferred: &deferred,
        locks: sharding.locks,
        ranking: &Ranking::default(),
    })?;
    Ok(split
        .shards
        .into_iter()
        .map(|shard| {
            let mut hooks = shard.hooks;
            // listed as they run: by the first step of each
            hooks.sort_by_key(|id| {
                plan.steps
                    .iter()
                    .position(|step| step.hook.as_ref() == Some(id))
            });
            Lane {
                steps: plan
                    .steps
                    .iter()
                    .filter(|step| step.hook.as_ref().is_some_and(|id| hooks.contains(id)))
                    .cloned()
                    .collect(),
                hooks,
                predicted_s: shard.predicted_s,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{GATE_STAGES, plan};
    use crate::flow::Zones;
    use crate::select::{Change, Manifest, Request, Runner, select};

    #[test]
    fn a_narrowed_hook_gets_its_packages_and_counts_as_deferred() {
        let config =
            "repos:\n-   repo: local\n    hooks:\n    -   id: test\n        always_run: true\n";
        let manifest = |path: &str, text: &str| Manifest {
            path: path.to_owned(),
            text: text.to_owned(),
        };
        let manifests = [
            manifest("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n"),
            manifest("a/Cargo.toml", "[package]\nname = \"a\"\n"),
            manifest("b/Cargo.toml", "[package]\nname = \"b\"\n"),
        ];
        let zones = Zones::default();
        let narrow = ["test".to_owned()];
        let selection = select(&Request {
            config: Some(config),
            base_config: None,
            files: &[],
            changes: &[Change::file("b/src/lib.rs")],
            full: None,
            full_on: &[],
            zones: &zones,
            zone_file: None,
            periodic: &std::collections::BTreeMap::new(),
            narrow: &narrow,
            narrow_enforce: false,
            manifests: &manifests,
            stages: &GATE_STAGES,
            runner: Runner::Prek,
        });
        let plan = plan(&selection, Some(config), &[], &GATE_STAGES, Runner::Prek);
        assert_eq!(
            plan.steps.first().map(|step| step.packages.join(" ")),
            Some("--package b".to_owned())
        );
        assert_eq!(plan.deferred, Some(vec!["test".to_owned()]));
    }

    const CONFIG: &str = "repos:\n-   repo: local\n    hooks:\n    -   id: a\n        files: ^a/\n    -   id: b\n        files: ^b/\n    -   id: late\n        stages: [pre-push]\n        always_run: true\n";

    fn planned(full: bool, stages: &[&str]) -> (Vec<String>, Option<Vec<String>>) {
        let zones = Zones::default();
        let selection = select(&Request {
            config: Some(CONFIG),
            base_config: None,
            files: &[],
            changes: &[Change::file("b/x")],
            full: full.then(|| "asked".to_owned()),
            full_on: &[],
            zones: &zones,
            zone_file: None,
            periodic: &std::collections::BTreeMap::new(),
            narrow: &[],
            narrow_enforce: false,
            manifests: &[],
            stages,
            runner: Runner::Prek,
        });
        let plan = plan(&selection, Some(CONFIG), &[], stages, Runner::Prek);
        let steps = plan.steps.iter().map(|s| s.command.join(" ")).collect();
        (steps, plan.deferred)
    }

    #[test]
    fn a_step_runs_one_hook_and_what_no_step_runs_is_deferred() {
        let (steps, deferred) = planned(false, &GATE_STAGES);
        assert_eq!(
            steps,
            [
                "prek run --all-files b",
                "prek run --all-files --hook-stage pre-push late"
            ]
        );
        assert_eq!(deferred, Some(vec!["a".to_owned()]));
        let (steps, deferred) = planned(true, &["pre-commit"]);
        assert_eq!(steps, ["prek run --all-files a", "prek run --all-files b"]);
        assert_eq!(deferred, Some(vec!["late".to_owned()]));
    }
}
