//! One function per subcommand.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, ValueEnum};
use serde::Serialize;
use tierline_core::budget;
use tierline_core::check::{
    CATALOGUE, Example, Finding, Options, RULES, Rule, Skip, State, about_skips,
    check as run_rules, find, parts_not_run, required_from_rules, version,
};
use tierline_core::flow;

use crate::checkout::{Disk, flow_file, tool_timeout};
use crate::limited;
use crate::output;
use crate::records;
use crate::tree::output_within;
use crate::waits::Waits;

/// The version of the `--json` shapes; a breaking change to one of them raises it.
pub(crate) const SCHEMA_VERSION: u32 = 1;

/// One line of `check --json` or `proof --json`.
#[derive(Serialize)]
pub(crate) struct Versioned<'a> {
    pub schema_version: u32,
    #[serde(flatten)]
    pub finding: &'a Finding,
}

/// A run that cannot do its work: a message and the exit code.
#[derive(Debug)]
pub(crate) struct Failure {
    pub message: String,
    pub code: u8,
}

impl Failure {
    /// Wrong input: exit 2.
    pub(crate) fn usage(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: 2,
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct CheckArgs {
    /// The checkout to check.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// Print failures as warnings and exit 0.
    #[arg(long)]
    warn: bool,
    /// Exit 2 when no rule fails but one that applies is unknown: it could not be judged.
    #[arg(long, conflicts_with = "warn")]
    strict: bool,
    /// The repo kind, instead of what the repo says.
    #[arg(long, default_value = "")]
    kind: String,
    /// A registry's kind mark, for the release rules of a repo that names no kind.
    #[arg(long, default_value = "")]
    registry_kind: String,
    /// A ref: judge the changelog entry of the changes since it.
    #[arg(long, default_value = "")]
    base: String,
    /// A required check of the default branch (repeatable).
    #[arg(long)]
    required: Vec<String>,
    /// A saved answer of GitHub's `repos/<owner>/<repo>/rules/branches/<branch>`, for the required checks.
    #[arg(long, conflicts_with = "required")]
    required_file: Option<PathBuf>,
    /// The latest released version of tierline (X.Y.Z): also judge whether the pins are behind it.
    #[arg(long, value_name = "VERSION", value_parser = release_version)]
    latest: Option<String>,
    /// Do not fail on one rule, which still shows as skipped (repeatable). A skip without a reason does not apply.
    /// `tierline rules` lists the rules.
    #[arg(long, value_name = "RULE=REASON", value_parser = skip_argument)]
    skip: Vec<Skip>,
    /// One JSON object per finding.
    #[arg(long)]
    json: bool,
    /// Another output: `ommascore` prints one `check-result/1` record per rule.
    #[arg(long, value_enum, conflicts_with = "json")]
    format: Option<Format>,
    /// The subject of the records, instead of `origin`'s owner/name (or the folder name).
    #[arg(long, requires = "format", value_parser = not_blank)]
    subject: Option<String>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Format {
    Ommascore,
}

pub(crate) fn not_blank(text: &str) -> Result<String, &'static str> {
    if text.trim().is_empty() {
        Err("the text is empty")
    } else {
        Ok(text.to_owned())
    }
}

fn release_version(text: &str) -> Result<String, &'static str> {
    version(text)
        .map(|_| text.to_owned())
        .ok_or("not an X.Y.Z version")
}

fn skip_argument(text: &str) -> Result<Skip, String> {
    let (rule, reason) = text.split_once('=').unwrap_or((text, ""));
    let known =
        find(rule).ok_or_else(|| format!("unknown rule `{rule}` (one of {})", RULES.join(", ")))?;
    Ok(Skip {
        rule: known.short().to_owned(),
        reason: reason.trim().to_owned(),
        added: None,
    })
}

pub(crate) fn check(args: &CheckArgs) -> Result<ExitCode, Failure> {
    let root = args
        .dir
        .canonicalize()
        .ok()
        .filter(|dir| dir.is_dir())
        .ok_or_else(|| Failure::usage(format!("{} is not a folder", args.dir.display())))?;
    let required = match &args.required_file {
        Some(path) => {
            let at = path.display();
            let text = std::fs::read_to_string(path)
                .map_err(|error| Failure::usage(format!("{at}: {error}")))?;
            let names =
                required_from_rules(&text).map_err(|why| Failure::usage(format!("{at}: {why}")))?;
            Some(names)
        }
        None => (!args.required.is_empty()).then(|| args.required.clone()),
    };
    let options = Options {
        kind: args.kind.clone(),
        registry_kind: args.registry_kind.clone(),
        base: args.base.clone(),
        required,
        skip: args.skip.clone(),
        latest: args.latest.clone().unwrap_or_default(),
    };
    let disk = Disk { root };
    let findings = run_rules(&disk, &options);
    let failed: Vec<&Finding> = findings.iter().filter(|f| f.fails()).collect();
    // with every rule that applies skipped, an empty result would read as a clean one
    let unchecked = findings
        .iter()
        .filter(|f| !about_skips(f))
        .all(|f| f.suppression.is_some() || f.state == State::NotApplicable);
    if matches!(args.format, Some(Format::Ommascore)) {
        let subject = args
            .subject
            .clone()
            .unwrap_or_else(|| records::subject_of(&disk, &disk.root));
        for record in records::records(&subject, &findings) {
            let line = serde_json::to_string(&record)
                .map_err(|error| Failure::usage(error.to_string()))?;
            output::line(&line);
        }
    } else if args.json {
        for finding in &findings {
            let versioned = Versioned {
                schema_version: SCHEMA_VERSION,
                finding,
            };
            let line = serde_json::to_string(&versioned)
                .map_err(|error| Failure::usage(error.to_string()))?;
            output::line(&line);
        }
    } else {
        let prefix = match (args.warn, std::env::var("GITHUB_ACTIONS").as_deref()) {
            (false, _) => "",
            (true, Ok("true")) => "::warning::",
            (true, _) => "warning: ",
        };
        for finding in &failed {
            output::line(&format!("{prefix}{}", finding.line()));
        }
        summary(&findings, &options, &failed);
    }
    if unchecked {
        output::error("dev-flow: every rule that applies is skipped, nothing was checked");
    }
    let unknown = findings
        .iter()
        .any(|f| f.state == State::Unknown && f.suppression.is_none());
    let code: u8 = if args.warn {
        0
    } else if unchecked || !failed.is_empty() {
        1
    } else if args.strict && unknown {
        2
    } else {
        0
    };
    Ok(ExitCode::from(code))
}

/// What was skipped, did not run or could not be told, each with its reason, then the count of rules in each.
fn summary(findings: &[Finding], options: &Options, failed: &[&Finding]) {
    let failed: BTreeSet<&str> = failed.iter().map(|f| f.rule).collect();
    let (mut skipped, mut not_run, mut unknown) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for finding in findings {
        if let Some(skip) = &finding.suppression {
            skipped.insert(finding.rule);
            let state = records::outcome(finding.state);
            output::error(&format!(
                "skipped ({}) dev-flow {}: {state}: {} [reason: {}]",
                skip.who, finding.rule, finding.message, skip.why
            ));
        } else if finding.state == State::Unknown {
            unknown.insert(finding.rule);
            output::error(&format!("unknown {}", finding.line()));
        } else if finding.state == State::NotApplicable {
            not_run.insert(finding.rule);
            output::error(&format!("not run {}", finding.line()));
        }
    }
    for (rule, what) in parts_not_run(findings, options) {
        not_run.insert(rule);
        output::error(&format!("not run dev-flow {rule}: {what}"));
    }
    output::error(&format!(
        "dev-flow: {} rules: {} failed, {} skipped, {} not run, {} unknown",
        RULES.len(),
        failed.len(),
        skipped.len(),
        not_run.len(),
        unknown.len()
    ));
}

#[derive(Debug, Args)]
pub(crate) struct RulesArgs {
    /// The checkout whose `[check] skip` says which rules are off.
    #[arg(default_value = ".")]
    dir: PathBuf,
    /// One JSON object per rule.
    #[arg(long)]
    json: bool,
}

pub(crate) fn rules(args: &RulesArgs) -> Result<ExitCode, Failure> {
    let file = flow_of(&args.dir)?;
    for rule in &CATALOGUE {
        // a skip without a reason does not apply
        let skip = file
            .check
            .skip
            .iter()
            .find(|skip| skip.rule == rule.short() && !skip.reason.is_empty());
        let reason = skip.map(|skip| tierline_core::text::printable(&skip.reason));
        if args.json {
            let object = serde_json::json!({
                "schema_version": SCHEMA_VERSION,
                "id": rule.id,
                "name": rule.name,
                "on": reason.is_none(),
                "reason": reason,
            });
            output::line(&object.to_string());
        } else {
            let state = reason.map_or_else(
                || "on".to_owned(),
                |why| format!("off (dev-flow.toml [check] skip: {why})"),
            );
            output::line(&format!("{}  {state}  {}", rule.id, rule.name));
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Debug, Args)]
pub(crate) struct ExplainArgs {
    /// A rule id (`dev-flow-tiers`) or its short name (`tiers`).
    id: String,
    /// One JSON object.
    #[arg(long)]
    json: bool,
}

fn example_json(example: &Example) -> serde_json::Value {
    let files: serde_json::Map<String, serde_json::Value> = example
        .files
        .iter()
        .map(|&(path, text)| (path.to_owned(), text.into()))
        .collect();
    serde_json::json!({"files": files, "args": example.args})
}

fn example_lines(title: &str, example: &Example) {
    let args = if example.args.is_empty() {
        String::new()
    } else {
        format!(" (check {})", example.args.join(" "))
    };
    output::line(&format!("\n{title}{args}:"));
    for (path, text) in example.files {
        output::line(&format!("  --- {path}"));
        for line in text.lines() {
            output::line(&format!("  {line}"));
        }
    }
}

fn entry_lines(rule: &Rule) {
    let options = if rule.options.is_empty() {
        "none".to_owned()
    } else {
        rule.options.join(", ")
    };
    output::line(&format!("{}: {}", rule.id, rule.name));
    output::line(&format!("what: {}", rule.what));
    output::line(&format!("why: {}", rule.why));
    output::line(&format!("fix: {}", rule.fix));
    output::line(&format!(
        "weight: {}  basis: {}  since: {}",
        rule.weight,
        rule.basis.text(),
        rule.since
    ));
    output::line(&format!("options: {options}"));
}

pub(crate) fn explain(args: &ExplainArgs) -> Result<ExitCode, Failure> {
    let rule = find(&args.id).ok_or_else(|| {
        Failure::usage(format!(
            "unknown rule `{}` (`tierline rules` lists them)",
            args.id
        ))
    })?;
    if args.json {
        let object = serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "id": rule.id,
            "name": rule.name,
            "what": rule.what,
            "why": rule.why,
            "bad": example_json(&rule.bad),
            "good": example_json(&rule.good),
            "fix": rule.fix,
            "weight": rule.weight,
            "basis": rule.basis.text(),
            "since": rule.since,
            "options": rule.options,
        });
        output::line(&object.to_string());
    } else {
        entry_lines(rule);
        example_lines("bad", &rule.bad);
        example_lines("good", &rule.good);
    }
    Ok(ExitCode::SUCCESS)
}

/// The limit of a tier for a repo.
pub(crate) struct Limit {
    name: &'static str,
    pub seconds: f64,
    source: budget::Source,
    /// The repo's `load-fair`.
    pub load_fair: bool,
}

/// The limit of a tier for the repo at `dir`.
pub(crate) fn limit_of(tier: &str, dir: &Path) -> Result<Limit, Failure> {
    let name = budget::name_of(tier).map_err(|error| Failure::usage(error.to_string()))?;
    if !dir.is_dir() {
        return Err(Failure::usage(format!("{} is not a folder", dir.display())));
    }
    let refused = |message: String| Failure { message, code: 1 };
    let file = flow_file(dir).map_err(|error| refused(error.to_string()))?;
    let (seconds, source) =
        budget::limit(name, file.as_ref()).map_err(|error| refused(error.to_string()))?;
    Ok(Limit {
        name,
        seconds,
        source,
        load_fair: file.is_some_and(|file| file.load_fair),
    })
}

pub(crate) fn budget(tier: &str, dir: &Path, json: bool) -> Result<ExitCode, Failure> {
    let Limit {
        name,
        seconds,
        source,
        ..
    } = limit_of(tier, dir)?;
    if json {
        let object = serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "tier": name,
            "seconds": seconds,
            "source": source.name(),
        });
        output::line(&object.to_string());
    } else {
        output::line(&seconds.to_string());
    }
    Ok(ExitCode::SUCCESS)
}

/// The valid `dev-flow.toml` of `dir` (the empty one when there is none), or a refusal as one line, exit 1.
pub(crate) fn flow_of(dir: &Path) -> Result<flow::FlowFile, Failure> {
    if !dir.is_dir() {
        return Err(Failure::usage(format!("{} is not a folder", dir.display())));
    }
    flow_file(dir)
        .map(Option::unwrap_or_default)
        .map_err(|error| Failure {
            message: error.to_string(),
            code: 1,
        })
}

/// Print `plain` lines, or `object` as one JSON line with `--json`.
fn print_flow(json: bool, object: &serde_json::Value, plain: &[String]) -> ExitCode {
    if json {
        output::line(&object.to_string());
    } else {
        for line in plain {
            output::line(line);
        }
    }
    ExitCode::SUCCESS
}

pub(crate) fn placement(dir: &Path, json: bool) -> Result<ExitCode, Failure> {
    let file = flow_of(dir)?;
    let plain: Vec<String> = file
        .placement
        .iter()
        .map(|(action, row)| {
            let parts = [
                row.needs_merged_tree
                    .map(|needs| format!("needs-merged-tree={needs}")),
                row.scope.as_ref().map(|scope| format!("scope={scope}")),
                row.cacheable_by
                    .as_ref()
                    .map(|by| format!("cacheable-by={by}")),
            ];
            let mut words = vec![action.clone()];
            words.extend(parts.into_iter().flatten());
            words.join(" ")
        })
        .collect();
    let object = serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "placement": file.placement,
    });
    Ok(print_flow(json, &object, &plain))
}

pub(crate) fn offline(dir: &Path, json: bool) -> Result<ExitCode, Failure> {
    let offline = flow_of(dir)?.offline;
    let object = serde_json::json!({"schema_version": SCHEMA_VERSION, "offline": offline});
    Ok(print_flow(json, &object, &[offline.to_string()]))
}

pub(crate) fn prepare(dir: &Path, json: bool) -> Result<ExitCode, Failure> {
    let lines = flow_of(dir)?.prepare;
    let object = serde_json::json!({"schema_version": SCHEMA_VERSION, "prepare": lines});
    Ok(print_flow(json, &object, &lines))
}

/// `agent-help`: the page an agent reads instead of the help of every subcommand.
pub(crate) fn agent_help() -> ExitCode {
    output::line(include_str!("agent_help.txt").trim_end());
    ExitCode::SUCCESS
}

#[derive(Debug, Args)]
pub(crate) struct TimeArgs {
    /// commit (T0), landing (T2), release or nightly.
    #[arg(long)]
    tier: String,
    /// The repo folder whose dev-flow.toml counts.
    #[arg(long, default_value = ".")]
    dir: PathBuf,
    #[command(flatten)]
    waits: Waits,
    #[command(flatten)]
    caller: limited::Caller,
    /// Write one JSON object about the finished run to this file: `run_s` (the counted seconds), `wall_s`,
    /// `waited_s`, `stopped`, `slowest_step` and, with --long, `long_seen`.
    #[arg(long, value_name = "FILE")]
    result: Option<PathBuf>,
    /// The command, after `--`.
    #[arg(last = true, required = true)]
    command: Vec<String>,
}

/// The `--result` file of a finished run; a write that fails is said and changes no exit code.
fn write_result(path: &Path, tier: &str, done: &limited::Done, long_asked: bool) {
    let slowest = done
        .slowest
        .as_ref()
        .map(|(step, seconds)| serde_json::json!({"name": step, "seconds": seconds}));
    let mut object = serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "tier": tier,
        "run_s": done.counted,
        "wall_s": done.wall,
        "waited_s": done.waited,
        "stopped": done.end == limited::End::Limit,
        "slowest_step": slowest,
    });
    if long_asked && let Some(fields) = object.as_object_mut() {
        fields.insert("long_seen".to_owned(), done.long_seen.into());
    }
    if let Err(error) = std::fs::write(path, format!("{object}\n")) {
        output::error(&format!(
            "tierline: --result {}: {error}",
            tierline_core::text::printable(&path.display().to_string())
        ));
    }
}

pub(crate) fn time(args: &TimeArgs) -> Result<ExitCode, Failure> {
    let Limit {
        name,
        seconds,
        source,
        load_fair,
    } = limit_of(&args.tier, &args.dir)?;
    let given = args.caller.limit.unwrap_or(seconds);
    let done = limited::run(
        &args.command,
        name,
        given,
        &args.caller,
        load_fair,
        &args.waits,
        &[],
    )?;
    if let Some(path) = &args.result {
        write_result(path, name, &done, !args.caller.longs.is_empty());
    }
    let limit = done.limit;
    let source = if limit > given {
        "--long"
    } else if args.caller.limit.is_some() {
        "--limit"
    } else {
        source.name()
    };
    let spent = args.caller.spent.unwrap_or(0.0);
    let earlier = args.caller.spent.map_or_else(String::new, |spent| {
        format!(", plus {spent:.1} s of earlier steps")
    });
    let took = done.took.as_secs_f64();
    let (wall, counted, waited) = (done.wall, done.counted, done.waited);
    let unknown = if done.load_unknown {
        ", load unknown: wall seconds counted"
    } else {
        ""
    };
    // whether the counted seconds can differ from the wall seconds, so that the messages name both
    let detailed = load_fair || args.waits.given();
    let left_out = if args.waits.given() {
        format!("{waited:.1} s waited, ")
    } else {
        String::new()
    };
    let fair = if load_fair { "fair " } else { "" };
    let both =
        format!("{wall:.1} s wall, {left_out}{counted:.1} s {fair}counted{unknown}{earlier}");
    if done.end == limited::End::Limit {
        let counted = if detailed {
            both
        } else {
            format!("{took:.0} s counted{earlier}")
        };
        let slowest = limited::slowest_text(done.slowest);
        output::error(&format!(
            "stopped: over twice the {name} time limit of {limit} s ({counted}); slowest step: {slowest}; limit: {source}; next: \
             make the slowest step faster; a limit this run cannot meet is raised with [[override]] and its reason; \
             if the gate of this tree already passed, carry the PASS record: re-ship without rerunning the gate"
        ));
    } else if detailed && counted + spent > limit {
        output::error(&format!(
            "warning: over the {name} time limit of {limit} s ({both})"
        ));
    } else if detailed && wall + spent > limit {
        let why = if waited > 0.0 {
            "without its waits"
        } else {
            "under load"
        };
        output::error(&format!(
            "note: within the {name} time limit of {limit} s {why} ({both})"
        ));
    } else if !detailed && took + spent > limit {
        output::error(&format!(
            "warning: over the {name} time limit of {limit} s ({took:.1} s{earlier})"
        ));
    }
    Ok(ExitCode::from(done.code))
}

pub(crate) fn backlog_files(mut files: Vec<String>, staged: bool) -> Result<ExitCode, Failure> {
    if staged {
        // The hook runs inside git: keep its GIT_* variables, they say which index is being committed.
        let mut git = std::process::Command::new("git");
        git.args(["diff", "--cached", "--name-only", "--diff-filter=ACMR"]);
        let done = output_within(&mut git, tool_timeout())
            .map_err(|error| Failure::usage(format!("git cannot run: {error}")))?;
        if !done.status.success() {
            let why = String::from_utf8_lossy(&done.stderr);
            return Err(Failure::usage(format!(
                "git diff --cached failed: {}",
                why.trim()
            )));
        }
        files.extend(
            String::from_utf8_lossy(&done.stdout)
                .lines()
                .map(str::to_owned),
        );
    }
    let found = tierline_core::backlog::item_files(&files);
    if found.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    for path in &found {
        output::line(&format!(
            "no-backlog-files: {}: items of this repo live in the backlog hub, not in files",
            tierline_core::text::printable(path)
        ));
    }
    output::line("File each item in the backlog, then drop the file: git rm --cached <file>");
    Ok(ExitCode::FAILURE)
}
