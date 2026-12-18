//! `wiring`: a hook runs `tierline check` at the version `dev-flow.toml` pins, and a CI job runs that hook, or a
//! CI job or a landing recipe calls `tierline run` for a gate tier.

use yaml_rust2::Yaml;

use super::Finding;
use super::ci::lands;
use super::repo::{Repo, Workflow};
use super::tiers::landing_line;
use crate::PACKAGE;
use crate::pattern::{Pattern, compile};
use crate::yaml;

const RULE: &str = "wiring";

static CALL: Pattern = Pattern::new(|| compile(r"\btierline(?:@\S+)? check\b"));
static HOOK_RUN: Pattern = Pattern::new(|| compile(r"\b(?:prek|pre-commit)(?:@\S+)? run\b(.*)"));
static TIER_RUN: Pattern = Pattern::new(|| {
    compile(r"\btierline(?:@\S+)? run\b[^;&|]*--tier[ =](?:landing|release|nightly)\b")
});
static PIN: Pattern = Pattern::new(|| compile(r"\bevocaslab-tierline(?:==|@)([0-9A-Za-z.+-]+)"));

static SKIP_VAR: Pattern = Pattern::new(|| compile(r"(?:^|\s)(?:PREK_)?SKIP=([^\s;&|]+)"));
static SEPARATOR: Pattern = Pattern::new(|| compile(r"&&|\|\||;|\|"));

/// `--warn` never fails, so a call with it is not a gate.
fn warns(command: &str) -> bool {
    command.split_whitespace().any(|word| word == "--warn")
}

/// The hook ids of a `SKIP` value.
fn ids_of(value: &str) -> impl Iterator<Item = String> {
    value
        .split(',')
        .map(|id| id.trim_matches([' ', '"', '\'']).to_owned())
        .filter(|id| !id.is_empty())
}

/// A hook whose entry is `tierline check`.
struct Hook {
    ids: Vec<String>,
    pins: Vec<String>,
}

fn hooks(repo: &Repo<'_>) -> Vec<Hook> {
    let default = repo.default_stages();
    repo.hooks()
        .into_iter()
        .filter_map(|hook| {
            let entry = yaml::text(yaml::get(hook, "entry"));
            let warned = warns(&entry)
                || yaml::items(yaml::get(hook, "args"))
                    .iter()
                    .any(|arg| warns(&yaml::text(Some(arg))));
            if !CALL.is_match(&entry) || warned {
                return None;
            }
            let mut stages: Vec<String> = yaml::items(yaml::get(hook, "stages"))
                .iter()
                .map(|s| yaml::text(Some(s)))
                .collect();
            if stages.is_empty() {
                stages.clone_from(&default);
            }
            if !stages.is_empty() && stages.iter().all(|s| s == "manual") {
                return None;
            }
            let ids = ["id", "alias"]
                .into_iter()
                .map(|key| yaml::text(yaml::get(hook, key)))
                .filter(|id| !id.is_empty())
                .collect();
            let pins = yaml::items(yaml::get(hook, "additional_dependencies"))
                .iter()
                .map(|d| yaml::text(Some(d)))
                .filter(|d| d.starts_with(PACKAGE))
                .collect();
            Some(Hook { ids, pins })
        })
        .collect()
}

/// One step of a workflow: its `run:` lines and the hooks that `SKIP` leaves out there.
struct Step {
    lines: Vec<String>,
    skipped: Vec<String>,
}

fn env_skips(node: &Yaml) -> Vec<String> {
    let Some(env) = yaml::get(node, "env") else {
        return Vec::new();
    };
    ["SKIP", "PREK_SKIP"]
        .into_iter()
        .flat_map(|key| ids_of(&yaml::text(yaml::get(env, key))).collect::<Vec<_>>())
        .collect()
}

fn steps(flow: &Workflow) -> Vec<Step> {
    let mut out = Vec::new();
    let jobs = yaml::get(&flow.data, "jobs").and_then(Yaml::as_hash);
    for job in jobs.into_iter().flat_map(|jobs| jobs.values()) {
        for step in yaml::items(yaml::get(job, "steps")) {
            let lines: Vec<String> = yaml::text(yaml::get(step, "run"))
                .replace("\\\n", " ")
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'))
                .map(str::to_owned)
                .collect();
            let mut skipped = env_skips(&flow.data);
            skipped.extend(env_skips(job));
            skipped.extend(env_skips(step));
            for line in lines
                .iter()
                .filter(|l| l.trim_start().starts_with("export "))
            {
                skipped.extend(
                    SKIP_VAR
                        .captures_iter(line)
                        .flat_map(|c| ids_of(&c[1]).collect::<Vec<_>>()),
                );
            }
            out.push(Step { lines, skipped });
        }
    }
    out
}

/// Whether a `prek run` command runs one of the hooks: it names one or none, and does not skip it.
fn runs_hook(command: &str, hooks: &[Hook], skipped: &[String]) -> bool {
    let Some(found) = HOOK_RUN.captures(command) else {
        return false;
    };
    let mut skipped = skipped.to_vec();
    // `SKIP=<ids> prek run`
    skipped.extend(
        SKIP_VAR
            .captures_iter(command)
            .flat_map(|c| ids_of(&c[1]).collect::<Vec<_>>()),
    );
    let mut words = found[1].split_whitespace();
    let mut named = Vec::new();
    while let Some(word) = words.next() {
        if let Some(value) = word.strip_prefix("--skip=") {
            skipped.extend(ids_of(value));
        } else if word == "--skip" {
            skipped.extend(words.next().into_iter().flat_map(ids_of));
        } else if matches!(
            word,
            "--stage"
                | "--hook-stage"
                | "--from-ref"
                | "--to-ref"
                | "-c"
                | "--config"
                | "-C"
                | "--cd"
        ) {
            let _value = words.next();
        } else if !word.starts_with('-') {
            named.push(word);
        }
    }
    hooks.iter().any(|hook| {
        let is_named = named.is_empty() || named.iter().any(|w| hook.ids.iter().any(|id| id == w));
        is_named && !hook.ids.iter().any(|id| skipped.contains(id))
    })
}

/// Whether a line calls `tierline run` for a gate tier with every hook able to run.
fn runs_gate(line: &str) -> bool {
    SEPARATOR.split(line).any(|command| {
        TIER_RUN.is_match(command)
            && !SKIP_VAR.is_match(command)
            && !command.split_whitespace().any(|word| word == "--dry-run")
    })
}

pub(super) fn check(repo: &Repo<'_>) -> Vec<Finding> {
    let tool = match &repo.flow {
        Some(Err(_)) => {
            return vec![Finding::unknown(
                RULE,
                "dev-flow.toml is refused, so no version is known",
            )];
        }
        Some(Ok(file)) => file.tool.as_str(),
        None => "",
    };
    let mut out = Vec::new();
    if tool.is_empty() {
        out.push(Finding::fail(
            RULE,
            "dev-flow.toml pins no version of this tool (tool = \"X.Y.Z\")",
        ));
    }
    let wanted = format!("{PACKAGE}=={tool}");
    let hooks = hooks(repo);
    if hooks.is_empty() {
        out.push(Finding::fail(
            RULE,
            "no hook in .pre-commit-config.yaml runs `tierline check`",
        ));
    }
    for hook in &hooks {
        if !tool.is_empty() && hook.pins != [wanted.as_str()] {
            let has = if hook.pins.is_empty() {
                "nothing".to_owned()
            } else {
                hook.pins.join(", ")
            };
            let id = hook.ids.first().map_or("?", String::as_str);
            out.push(Finding::fail(
                RULE,
                format!("hook `{id}` must pin {wanted} in additional_dependencies (it pins {has})"),
            ));
        }
    }
    let mut in_ci = landing_line(repo, runs_gate);
    for flow in &repo.workflows {
        let all = steps(flow);
        for (line, skipped) in all
            .iter()
            .flat_map(|step| step.lines.iter().map(|line| (line, &step.skipped)))
        {
            let direct = CALL.is_match(line);
            let gates = SEPARATOR.split(line).any(|command| {
                (CALL.is_match(command) && !warns(command))
                    || runs_hook(command, &hooks, skipped)
                    || (skipped.is_empty() && runs_gate(command))
            });
            if lands(flow) && gates {
                in_ci = true;
            }
            if tool.is_empty() {
                continue;
            }
            let pins: Vec<&str> = PIN
                .captures_iter(line)
                .filter_map(|c| c.get(1).map(|m| m.as_str()))
                .collect();
            let file = &flow.file;
            if let Some(other) = pins.iter().find(|pin| **pin != tool) {
                out.push(Finding::fail(
                    RULE,
                    format!("{file} pins {PACKAGE}=={other}, dev-flow.toml says {tool}"),
                ));
            } else if direct && pins.is_empty() {
                out.push(Finding::fail(
                    RULE,
                    format!("{file} runs `tierline check` without the pin {wanted}"),
                ));
            }
        }
    }
    if !in_ci {
        out.push(Finding::fail(
            RULE,
            "no CI job of a landing-tier workflow runs the check (`prek run <hook> --all-files`)\
             \x20and no landing recipe calls `tierline run --tier landing`",
        ));
    }
    if out.is_empty() {
        out.push(Finding::ok(RULE, tool));
    }
    out
}
