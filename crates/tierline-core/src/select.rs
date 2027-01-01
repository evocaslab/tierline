//! Which hooks of a prek or pre-commit config a diff needs.
//!
//! Every doubt selects the hook or asks for a full run: a hook is skipped only when the config shows that no touched
//! path concerns it.

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde::Serialize;
use yaml_rust2::Yaml;

use crate::flow::{ZoneFile, Zones};
use crate::yaml;

mod narrow;
mod types;
mod zones;

pub use narrow::{Manifest, Narrowed};
pub use zones::periodic_state;

/// The config files of a hook runner, by name.
const CONFIG_NAMES: [&str; 3] = [
    ".pre-commit-config.yaml",
    ".pre-commit-config.yml",
    "prek.toml",
];

/// Paths that force a full run, before the repo's `[select] full-on`: `prek.toml`, `dev-flow.toml`, the list of
/// submodules and lockfiles. Edits to the root `.pre-commit-config.ya?ml` are diffed hook by hook instead.
const FULL_ON: [&str; 2] = [
    r"(^|/)(prek\.toml|dev-flow\.toml|\.gitmodules)$",
    r"(^|/)(Cargo\.lock|uv\.lock|poetry\.lock|pdm\.lock|Pipfile\.lock|pixi\.lock|conda-lock\.yml|package-lock\.json|npm-shrinkwrap\.json|pnpm-lock\.yaml|yarn\.lock|bun\.lockb?|deno\.lock|Gemfile\.lock|composer\.lock|go\.sum|flake\.lock|Podfile\.lock|pubspec\.lock|gradle\.lockfile|\.terraform\.lock\.hcl)$",
];

/// Whether the root hook config (`.pre-commit-config.yaml` or `.pre-commit-config.yml`) is among `changes`.
#[must_use]
pub fn config_changed(changes: &[Change]) -> bool {
    changes.iter().any(|change| {
        matches!(
            change.path.as_str(),
            ".pre-commit-config.yaml" | ".pre-commit-config.yml"
        )
    })
}

/// Freshness state of a periodic/nightly tier for a zone at select time.
///
/// Any missing, stale, red, foreign-host, hook-less, or non-ancestor record is represented as `ok = false`,
/// failing open so the zone's hooks run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodicState {
    /// Whether a fresh green record on this host for an ancestor of `merge-base` exists.
    pub ok: bool,
    /// Hook ids known to have passed in that record.
    pub passed_hooks: Vec<String>,
    /// Whether the record listed per-hook results (when `false`, the zone fails open).
    pub has_hooks: bool,
    /// Why the periodic check failed open, when `ok` is `false`.
    pub reason: Option<String>,
}

/// One touched path; a rename gives two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Relative to the repo root.
    pub path: String,
    /// A symbolic link on either side.
    pub symlink: bool,
    /// A submodule on either side.
    pub submodule: bool,
}

impl Change {
    /// A change of an ordinary file.
    #[must_use]
    pub fn file(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            symlink: false,
            submodule: false,
        }
    }
}

/// The changes in the output of `git diff --raw -z -M`, `None` when it is not that.
#[must_use]
pub fn raw_changes(output: &str) -> Option<Vec<Change>> {
    let mut words = output.split_terminator('\0');
    let mut found = Vec::new();
    while let Some(header) = words.next() {
        let fields: Vec<&str> = header.strip_prefix(':')?.split(' ').collect();
        let [old, new, _, _, status] = fields[..] else {
            return None;
        };
        let either = |mode| old == mode || new == mode;
        let paths = if status.starts_with(['R', 'C']) { 2 } else { 1 };
        for _ in 0..paths {
            found.push(Change {
                path: words.next()?.to_owned(),
                symlink: either("120000"),
                submodule: either("160000"),
            });
        }
    }
    Some(found)
}

/// The program the printed commands call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runner {
    /// Takes several hook ids in one call.
    Prek,
    /// Takes one hook id in a call.
    PreCommit,
}

impl Runner {
    const fn name(self) -> &'static str {
        match self {
            Self::Prek => "prek",
            Self::PreCommit => "pre-commit",
        }
    }
}

/// What a selection is made from.
#[derive(Debug)]
pub struct Request<'a> {
    /// The text of the hook config, `None` without one.
    pub config: Option<&'a str>,
    /// The text of the root hook config at the merge base, when the root hook config changed.
    /// `None` when it did not change, or when the base config could not be read (which fails open to full).
    pub base_config: Option<&'a str>,
    /// Every file of the checkout, to find nested configs.
    pub files: &'a [String],
    /// The touched paths.
    pub changes: &'a [Change],
    /// Why the caller already knows that everything must run.
    pub full: Option<String>,
    /// `[select] full-on` of `dev-flow.toml`, regular expressions.
    pub full_on: &'a [String],
    /// `[select] mode` and `zones`: the zoned hooks and the paths they look at.
    pub zones: &'a Zones,
    /// Parsed zone file (`structure.yaml` by default), when any zone uses `zone:<name>` references.
    /// `None` when no `zone:` reference is used, or when the zone file is missing or unreadable (failing open).
    pub zone_file: Option<&'a ZoneFile>,
    /// Freshness state of each zone with `[select.zones.<name>] requires-periodic`, by zone name.
    pub periodic: &'a BTreeMap<String, PeriodicState>,
    /// `[select.narrow] cargo`: the ids of the hooks to narrow to workspace packages.
    pub narrow: &'a [String],
    /// `[select.narrow] mode = "enforce"`: emit narrowed package commands instead of whole-workspace commands.
    pub narrow_enforce: bool,
    /// The `Cargo.toml` files of the checkout; none are needed without `narrow`.
    pub manifests: &'a [Manifest],
    /// The stages of the gate, in the order to run them.
    pub stages: &'a [&'a str],
    /// The program of the commands.
    pub runner: Runner,
}

/// Whether the diff alone decides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The named hooks are enough.
    #[default]
    Selective,
    /// Every hook runs.
    Full,
}

/// A hook id and why it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Picked {
    /// The hook id.
    pub id: String,
    /// The rule that picked it.
    pub why: String,
}

/// The answer: what runs, what does not, and the commands to run.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Selection {
    /// Selective or full.
    pub mode: Mode,
    /// Why the run is full.
    pub reason: Option<String>,
    /// Hooks the diff concerns.
    pub selected: Vec<Picked>,
    /// Hooks that run because the config cannot tell.
    pub unknown: Vec<Picked>,
    /// Hooks of the asked stages that the diff does not concern.
    pub skipped: Vec<String>,
    /// Hooks an enforced zone would skip; they still run.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub would_skip: Vec<String>,
    /// The effective mode (`"enforce"` or `"shadow"`) of each configured zone.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub zone_modes: BTreeMap<String, String>,
    /// Hooks that need only some workspace packages; `command` runs them narrowed only when `narrow_enforce` is set.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub narrowed: Vec<Narrowed>,
    /// Argument vectors, to run in order; none when nothing has to run.
    pub command: Vec<Vec<String>>,
}

/// A pattern of the config or of `full-on`; `Err` holds one that cannot be trusted here.
type Pattern = Result<Regex, String>;

/// Compile a Python pattern. One that does not compile, or that may mean something else to this engine, is refused.
pub(crate) fn pattern(source: &str) -> Pattern {
    let other_meaning = ["[[", "&&", "~~", r"\<", r"\>"]
        .iter()
        .any(|part| source.contains(part))
        // in verbose mode this engine also ignores spaces and `#` inside a class
        || (source.contains("(?x")
            && source.split('[').skip(1).any(|class| {
                class
                    .split(']')
                    .next()
                    .is_some_and(|inside| inside.contains([' ', '#']))
            }));
    if other_meaning {
        return Err(source.to_owned());
    }
    Regex::new(source).map_err(|_| source.to_owned())
}

#[derive(Debug)]
struct Hook {
    id: String,
    /// Empty: every stage.
    stages: Vec<String>,
    always_run: bool,
    files: Option<Pattern>,
    exclude: Option<Pattern>,
    types: Vec<String>,
    types_or: Vec<String>,
    exclude_types: Vec<String>,
    /// The words of `entry` and `args`.
    words: Vec<String>,
}

struct Config {
    /// A `repo: meta` hook is listed.
    meta: bool,
    files: Option<Pattern>,
    exclude: Option<Pattern>,
    hooks: Vec<Hook>,
}

fn strings(value: Option<&Yaml>) -> Option<Vec<String>> {
    match value {
        None | Some(Yaml::Null) => Some(Vec::new()),
        Some(Yaml::Array(list)) => list
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect(),
        Some(_) => None,
    }
}

/// `Some(None)`: not set; `None`: not a string.
#[expect(
    clippy::option_option,
    reason = "not set and wrongly shaped are two answers, and `?` passes on the second"
)]
fn optional_pattern(value: Option<&Yaml>) -> Option<Option<Pattern>> {
    match value {
        None | Some(Yaml::Null) => Some(None),
        Some(Yaml::String(source)) => Some(Some(pattern(source))),
        Some(_) => None,
    }
}

/// The name of a stage since pre-commit 4.
fn stage_name(stage: &str) -> String {
    match stage {
        "commit" => "pre-commit",
        "push" => "pre-push",
        "merge-commit" => "pre-merge-commit",
        other => other,
    }
    .to_owned()
}

fn hook(data: &Yaml, default_stages: &[String]) -> Option<Hook> {
    let id = yaml::get(data, "id").and_then(Yaml::as_str)?;
    let mut stages = strings(yaml::get(data, "stages"))?;
    if stages.is_empty() {
        stages = default_stages.to_vec();
    }
    let mut texts = strings(yaml::get(data, "args"))?;
    texts.push(yaml::text(yaml::get(data, "entry")));
    let words = texts
        .iter()
        .flat_map(|text| text.split(|c: char| c.is_whitespace() || "=;&|()'\"".contains(c)))
        .map(|word| word.trim_start_matches("./").to_owned())
        .filter(|word| !word.is_empty())
        .collect();
    Some(Hook {
        id: id.to_owned(),
        stages: stages.iter().map(|stage| stage_name(stage)).collect(),
        always_run: yaml::truthy(yaml::get(data, "always_run")),
        files: optional_pattern(yaml::get(data, "files"))?,
        exclude: optional_pattern(yaml::get(data, "exclude"))?,
        types: strings(yaml::get(data, "types"))?,
        types_or: strings(yaml::get(data, "types_or"))?,
        exclude_types: strings(yaml::get(data, "exclude_types"))?,
        words,
    })
}

/// The config, or why everything must run.
fn config(text: &str) -> Result<Config, String> {
    let bad = || "the hook config cannot be read".to_owned();
    let data = yaml::parse(text).ok_or_else(bad)?;
    let default_stages = strings(yaml::get(&data, "default_stages")).ok_or_else(bad)?;
    let repos = yaml::get(&data, "repos")
        .and_then(Yaml::as_vec)
        .ok_or_else(bad)?;
    let mut hooks = Vec::new();
    let mut meta = false;
    for repo in repos {
        meta |= yaml::text(yaml::get(repo, "repo")) == "meta";
        let listed = yaml::get(repo, "hooks")
            .and_then(Yaml::as_vec)
            .ok_or_else(bad)?;
        for data in listed {
            hooks.push(hook(data, &default_stages).ok_or_else(bad)?);
        }
    }
    Ok(Config {
        meta,
        files: optional_pattern(yaml::get(&data, "files")).ok_or_else(bad)?,
        exclude: optional_pattern(yaml::get(&data, "exclude")).ok_or_else(bad)?,
        hooks,
    })
}

/// A config beside the root one, whose hooks are not read here.
fn other_config(files: &[String]) -> Option<String> {
    let nested = files.iter().find(|path| {
        path.rsplit_once('/')
            .is_some_and(|(_, name)| CONFIG_NAMES.contains(&name))
    });
    if let Some(path) = nested {
        return Some(format!("nested hook config: {path}"));
    }
    files
        .iter()
        .any(|path| path == "prek.toml")
        .then(|| "prek.toml is not read".to_owned())
}

/// An id that a runner would read as an option or as a selector of another kind.
fn odd_id(hooks: &[Hook]) -> Option<String> {
    hooks
        .iter()
        .find(|hook| hook.id.starts_with('-') || hook.id.contains([':', '/']))
        .map(|hook| format!("a hook id cannot be passed on: {}", hook.id))
}

/// A hook id of the asked stages, with each stage a call of it is needed in.
#[derive(Debug)]
pub(crate) struct Staged<'a> {
    pub id: String,
    pub stages: Vec<&'a str>,
}

/// Every hook id of the asked stages in config order, or why the config does not name them all.
pub(crate) fn staged<'a>(
    text: Option<&str>,
    files: &[String],
    stages: &[&'a str],
) -> Result<Vec<Staged<'a>>, String> {
    let config = config(text.ok_or("there is no hook config")?)?;
    if let Some(why) = other_config(files).or_else(|| odd_id(&config.hooks)) {
        return Err(why);
    }
    let mut out: Vec<Staged<'a>> = Vec::new();
    for hook in &config.hooks {
        let Some(stage) = slot(hook, stages) else {
            continue;
        };
        match out.iter_mut().find(|found| found.id == hook.id) {
            Some(found) if found.stages.contains(&stage) => {}
            Some(found) => found.stages.push(stage),
            None => out.push(Staged {
                id: hook.id.clone(),
                stages: vec![stage],
            }),
        }
    }
    Ok(out)
}

/// Wrap `command` with `TIERLINE_PACKAGES` when `packages` is non-empty.
#[must_use]
pub fn narrowed_command(command: Vec<String>, packages: &[String]) -> Vec<String> {
    if packages.is_empty() {
        return command;
    }
    let mut wrapped = vec![
        "env".to_owned(),
        format!("{}={}", crate::run::PACKAGES_VARIABLE, packages.join(" ")),
    ];
    wrapped.extend(command);
    wrapped
}

/// The calls that run the ids of `hooks`, pairs of (id, stage): the stages in the asked order.
pub(crate) fn commands(
    runner: Runner,
    stages: &[&str],
    hooks: &[(&str, &str)],
) -> Vec<Vec<String>> {
    let mut command = Vec::new();
    for stage in stages {
        let mut ids: Vec<&str> = Vec::new();
        for &(id, at) in hooks {
            if at == *stage && !ids.contains(&id) {
                ids.push(id);
            }
        }
        match runner {
            // a call without ids would run everything
            Runner::Prek if !ids.is_empty() => command.push(call(runner, stage, &ids)),
            Runner::Prek => {}
            Runner::PreCommit => command.extend(ids.iter().map(|id| call(runner, stage, &[id]))),
        }
    }
    command
}

/// Like [`commands`], but hooks listed in `narrowed` get their own command wrapped with `TIERLINE_PACKAGES`.
fn commands_with_narrow(
    runner: Runner,
    stages: &[&str],
    hooks: &[(&str, &str)],
    narrowed: &[Narrowed],
) -> Vec<Vec<String>> {
    if narrowed.is_empty() {
        return commands(runner, stages, hooks);
    }
    let mut command = Vec::new();
    for stage in stages {
        let mut whole: Vec<(&str, &str)> = Vec::new();
        let mut narrow_calls: Vec<(&str, &[String])> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for &(id, at) in hooks {
            if at != *stage || seen.contains(&id) {
                continue;
            }
            seen.push(id);
            if let Some(found) = narrowed.iter().find(|n| n.id == id) {
                narrow_calls.push((id, &found.args));
            } else {
                whole.push((id, *stage));
            }
        }
        command.extend(commands(runner, &[stage], &whole));
        for (id, args) in narrow_calls {
            command.push(narrowed_command(call(runner, stage, &[id]), args));
        }
    }
    command
}

/// Why the changes or the files of the repo ask for everything.
fn full_reason(request: &Request<'_>) -> Option<String> {
    if let Some(why) = other_config(request.files) {
        return Some(why);
    }
    if let Some(change) = request.changes.iter().find(|change| change.submodule) {
        return Some(format!("a submodule changed: {}", change.path));
    }
    if let Some(change) = request
        .changes
        .iter()
        .find(|change| change.path.contains('\u{fffd}'))
    {
        return Some(format!("a path is not UTF-8: {}", change.path));
    }
    for source in FULL_ON
        .into_iter()
        .chain(request.full_on.iter().map(String::as_str))
    {
        let Ok(found) = pattern(source) else {
            return Some(format!("a full-on pattern is not decidable: {source}"));
        };
        if let Some(change) = request
            .changes
            .iter()
            .find(|change| found.is_match(&change.path))
        {
            return Some(format!("full-on: {}", change.path));
        }
    }
    None
}

enum Verdict {
    Selected(String),
    Unknown(String),
    Skipped,
}

/// Whether the hook's own patterns and the top-level ones let `path` through; all of them compile by now.
fn passes(config: &Config, hook: &Hook, path: &str) -> bool {
    let matches = |found: &Option<Pattern>, unset: bool| match found {
        Some(Ok(regex)) => regex.is_match(path),
        _ => unset,
    };
    matches(&config.files, true)
        && !matches(&config.exclude, false)
        && matches(&hook.files, true)
        && !matches(&hook.exclude, false)
}

fn verdict(config: &Config, hook: &Hook, changes: &[Change]) -> Verdict {
    if hook.always_run {
        return Verdict::Selected("always_run".to_owned());
    }
    let patterns = [&config.files, &config.exclude, &hook.files, &hook.exclude];
    if let Some(source) = patterns
        .into_iter()
        .find_map(|found| found.as_ref().and_then(|p| p.as_ref().err()))
    {
        return Verdict::Unknown(format!("pattern: {source}"));
    }
    if let Some(change) = changes
        .iter()
        .find(|change| hook.words.contains(&change.path))
    {
        return Verdict::Selected(format!("entry: {}", change.path));
    }
    if hook.files.is_none() {
        // all files: any touched path, whatever the excludes and types say
        return changes.first().map_or(Verdict::Skipped, |change| {
            Verdict::Selected(format!("no files: {}", change.path))
        });
    }
    let mut unknown = None;
    for change in changes {
        if !passes(config, hook, &change.path) {
            continue;
        }
        match types::decide(change, &hook.types, &hook.types_or, &hook.exclude_types) {
            Some(true) => return Verdict::Selected(format!("files: {}", change.path)),
            Some(false) => {}
            None => unknown = Some(format!("types: {}", change.path)),
        }
    }
    unknown.map_or(Verdict::Skipped, Verdict::Unknown)
}

/// The hooks that no file of the checkout reaches: the runner skips them, so a call of one runs nothing. A file whose
/// name does not say its types and a pattern that cannot be trusted count as reaching, so a hook is named only when it
/// is sure.
#[must_use]
pub fn idle_hooks(text: Option<&str>, files: &[String]) -> BTreeSet<String> {
    let Some(Ok(config)) = text.map(config) else {
        return BTreeSet::new();
    };
    let finds_a_file = |hook: &Hook| {
        let patterns = [&config.files, &config.exclude, &hook.files, &hook.exclude];
        hook.always_run
            || patterns.into_iter().flatten().any(Result::is_err)
            || files.iter().any(|path| {
                passes(&config, hook, path)
                    && types::decide(
                        &Change::file(path),
                        &hook.types,
                        &hook.types_or,
                        &hook.exclude_types,
                    ) != Some(false)
            })
    };
    let (reached, idle): (Vec<&Hook>, Vec<&Hook>) =
        config.hooks.iter().partition(|hook| finds_a_file(hook));
    let mut names: BTreeSet<String> = idle.iter().map(|hook| hook.id.clone()).collect();
    for hook in reached {
        names.remove(&hook.id);
    }
    names
}

/// The first of the asked stages the hook runs in.
fn slot<'a>(hook: &Hook, stages: &[&'a str]) -> Option<&'a str> {
    stages
        .iter()
        .copied()
        .find(|stage| hook.stages.is_empty() || hook.stages.iter().any(|s| s == stage))
}

/// `<runner> run --all-files [--hook-stage S] [ID...]`
fn call(runner: Runner, stage: &str, ids: &[&str]) -> Vec<String> {
    let mut words = vec![runner.name(), "run", "--all-files"];
    if stage != "pre-commit" {
        words.extend(["--hook-stage", stage]);
    }
    words.extend(ids);
    words.into_iter().map(str::to_owned).collect()
}

/// Every hook runs; without a readable config, every asked stage is called.
fn full(request: &Request<'_>, hooks: Option<&[Hook]>, reason: String) -> Selection {
    let mut selected: Vec<Picked> = Vec::new();
    for hook in hooks.unwrap_or_default() {
        if slot(hook, request.stages).is_some() && !selected.iter().any(|p| p.id == hook.id) {
            selected.push(Picked {
                id: hook.id.clone(),
                why: "full run".to_owned(),
            });
        }
    }
    let command = request
        .stages
        .iter()
        .filter(|stage| hooks.is_none_or(|hooks| hooks.iter().any(|h| slot(h, &[stage]).is_some())))
        .map(|stage| call(request.runner, stage, &[]))
        .collect();
    Selection {
        mode: Mode::Full,
        reason: Some(reason),
        selected,
        command,
        zone_modes: request.zones.modes(),
        ..Selection::default()
    }
}

/// Pair each hook id with its `(repo_meta, hook_yaml)` definitions in order.
fn hook_signatures(data: &Yaml) -> Result<BTreeMap<String, Vec<(Yaml, Yaml)>>, String> {
    let bad = || "hook config cannot be parsed for redefined-hook diff".to_owned();
    let repos = yaml::get(data, "repos")
        .and_then(Yaml::as_vec)
        .ok_or_else(bad)?;
    let mut map: BTreeMap<String, Vec<(Yaml, Yaml)>> = BTreeMap::new();
    let hooks_key = Yaml::String("hooks".to_owned());
    for repo in repos {
        let repo_hash = repo.as_hash().ok_or_else(bad)?;
        let mut meta = repo_hash.clone();
        let _removed = meta.remove(&hooks_key);
        let meta = Yaml::Hash(meta);
        let hooks = repo_hash
            .get(&hooks_key)
            .and_then(Yaml::as_vec)
            .ok_or_else(bad)?;
        for hook in hooks {
            let id = yaml::get(hook, "id")
                .and_then(Yaml::as_str)
                .ok_or_else(bad)?;
            map.entry(id.to_owned())
                .or_default()
                .push((meta.clone(), hook.clone()));
        }
    }
    Ok(map)
}

/// Hook ids whose definition (or enclosing repo metadata such as `rev`) changed between `base_text` and `head_text`.
///
/// Returns `Err` (forcing a full run) when either file cannot be parsed or any top-level key outside `repos` changed.
fn redefined_hooks(base_text: &str, head_text: &str) -> Result<BTreeSet<String>, String> {
    let base =
        yaml::parse(base_text).ok_or_else(|| "base hook config cannot be parsed".to_owned())?;
    let head = yaml::parse(head_text).ok_or_else(|| "hook config cannot be parsed".to_owned())?;
    let (Some(base_map), Some(head_map)) = (base.as_hash(), head.as_hash()) else {
        return Err("hook config must be a mapping".to_owned());
    };
    let repos_key = Yaml::String("repos".to_owned());
    for key in base_map.keys().chain(head_map.keys()) {
        if *key == repos_key {
            continue;
        }
        if base_map.get(key) != head_map.get(key) {
            return Err(format!(
                "hook config top-level key changed: {}",
                yaml::text(Some(key))
            ));
        }
    }
    let base_hooks = hook_signatures(&base)?;
    let head_hooks = hook_signatures(&head)?;
    Ok(head_hooks
        .into_iter()
        .filter(|(id, sigs)| base_hooks.get(id) != Some(sigs))
        .map(|(id, _)| id)
        .collect())
}

/// The answer for hooks judged one by one; hooks of one id count as one, and the surest verdict wins.
fn selective(request: &Request<'_>, config: &Config, redefined: &BTreeSet<String>) -> Selection {
    let mut forced = redefined.clone();
    let scoped: Vec<(&Hook, &str, Verdict)> = config
        .hooks
        .iter()
        .filter_map(|hook| {
            let stage = slot(hook, request.stages)?;
            let found = if redefined.contains(&hook.id) {
                Verdict::Selected("hook definition changed".to_owned())
            } else {
                let mut found = verdict(config, hook, request.changes);
                if let Some(extra) =
                    zones::extra_input_match(request.zones, &hook.id, request.changes)
                {
                    match (&found, &extra) {
                        (_, Verdict::Selected(_)) | (Verdict::Skipped, Verdict::Unknown(_)) => {
                            forced.insert(hook.id.clone());
                            found = extra;
                        }
                        _ => {}
                    }
                }
                found
            };
            Some((hook, stage, found))
        })
        .collect();
    let mut out = Selection::default();
    let known = |list: &[Picked], id: &str| list.iter().any(|p| p.id == id);
    for (hook, _, found) in &scoped {
        if let Verdict::Selected(why) = found
            && !known(&out.selected, &hook.id)
        {
            out.selected.push(Picked {
                id: hook.id.clone(),
                why: why.clone(),
            });
        }
    }
    for (hook, _, found) in &scoped {
        if let Verdict::Unknown(why) = found
            && !known(&out.selected, &hook.id)
            && !known(&out.unknown, &hook.id)
        {
            out.unknown.push(Picked {
                id: hook.id.clone(),
                why: why.clone(),
            });
        }
    }
    out.zone_modes = request.zones.modes();
    let (enforced_skipped, shadow_would_skip) = zones::cleared(request, &scoped, &forced);
    out.selected
        .retain(|picked| !enforced_skipped.contains(&picked.id));
    out.unknown
        .retain(|picked| !enforced_skipped.contains(&picked.id));
    out.would_skip = shadow_would_skip
        .into_iter()
        .filter(|id| known(&out.selected, id) || known(&out.unknown, id))
        .collect();
    let runs = |id: &str| known(&out.selected, id) || known(&out.unknown, id);
    let mut skipped: Vec<String> = Vec::new();
    for (hook, ..) in &scoped {
        if !runs(&hook.id) && !skipped.contains(&hook.id) {
            skipped.push(hook.id.clone());
        }
    }
    // every hook of a picked id runs, so each of their stages is called
    let picked: Vec<(&str, &str)> = scoped
        .iter()
        .filter(|(hook, ..)| runs(&hook.id))
        .map(|&(hook, stage, _)| (hook.id.as_str(), stage))
        .collect();
    out.narrowed = narrow::narrowed(
        request,
        out.selected
            .iter()
            .chain(&out.unknown)
            .map(|p| p.id.as_str())
            // a redefined hook may not be what its zones were written for
            .filter(|id| !redefined.contains(*id)),
    );
    let command = if request.narrow_enforce {
        commands_with_narrow(request.runner, request.stages, &picked, &out.narrowed)
    } else {
        commands(request.runner, request.stages, &picked)
    };
    out.skipped = skipped;
    out.command = command;
    out
}

/// Name the hooks the changes need.
#[must_use]
pub fn select(request: &Request<'_>) -> Selection {
    let head_text = request.config;
    let read = head_text
        .ok_or_else(|| "there is no hook config".to_owned())
        .and_then(config)
        .and_then(|config| {
            if config.meta {
                Err("the hook config has a `repo: meta` hook".to_owned())
            } else {
                Ok(config)
            }
        });
    let config = match read {
        Ok(config) => config,
        Err(why) => {
            let reason = request.full.clone().unwrap_or(why);
            return full(request, None, reason);
        }
    };
    let mut redefined = BTreeSet::new();
    let config_reason = if config_changed(request.changes) {
        match (request.base_config, head_text) {
            (Some(base_text), Some(head_text)) => match redefined_hooks(base_text, head_text) {
                Ok(ids) => {
                    redefined = ids;
                    None
                }
                Err(why) => Some(why),
            },
            _ => Some("hook config changed without readable base config".to_owned()),
        }
    } else {
        None
    };
    let reason = request
        .full
        .clone()
        .or_else(|| full_reason(request))
        .or_else(|| odd_id(&config.hooks))
        .or(config_reason);
    match reason {
        Some(reason) => full(request, Some(&config.hooks), reason),
        None => selective(request, &config, &redefined),
    }
}

#[cfg(test)]
mod tests;
