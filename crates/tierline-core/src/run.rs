//! The plan of `tierline run`: one call of the hook runner for each hook a selection names.

use serde::Serialize;

use crate::select::{self, Mode, Runner, Selection, Staged};

/// The stages of a whole gate: a run that leaves out one of their hooks defers it.
pub const GATE_STAGES: [&str; 2] = ["pre-commit", "pre-push"];

/// One call of the hook runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// The hook id; `None` when the config does not name the hooks and the call runs a whole stage.
    pub hook: Option<String>,
    /// The stage of the call.
    pub stage: String,
    /// The argument vector.
    pub command: Vec<String>,
}

/// What a selection is run as.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// The calls, stage by stage in the asked order, the hooks of a stage in config order.
    pub steps: Vec<Step>,
    /// The hooks of the gate that no step runs; `None` when that cannot be told.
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
                        }),
                );
            }
        }
    }
    let deferred = select::staged(config, files, &GATE_STAGES).ok().map(|all| {
        all.into_iter()
            .map(|hook| hook.id)
            .filter(|id| {
                !steps
                    .iter()
                    .any(|step| step.hook.as_deref() == Some(id.as_str()))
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
            }
        })
        .collect();
    let whole = selection.mode == Mode::Full && GATE_STAGES.iter().all(|s| stages.contains(s));
    Plan {
        steps,
        deferred: whole.then(Vec::new),
    }
}

#[cfg(test)]
mod tests {
    use super::{GATE_STAGES, plan};
    use crate::flow::Zones;
    use crate::select::{Change, Request, Runner, select};

    const CONFIG: &str = "repos:\n-   repo: local\n    hooks:\n    -   id: a\n        files: ^a/\n    -   id: b\n        files: ^b/\n    -   id: late\n        stages: [pre-push]\n        always_run: true\n";

    fn planned(full: bool, stages: &[&str]) -> (Vec<String>, Option<Vec<String>>) {
        let zones = Zones::default();
        let selection = select(&Request {
            config: Some(CONFIG),
            files: &[],
            changes: &[Change::file("b/x")],
            full: full.then(|| "asked".to_owned()),
            full_on: &[],
            zones: &zones,
            narrow: &[],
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
