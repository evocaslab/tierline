//! Which hooks of a prek or pre-commit config a diff needs.
//!
//! Every doubt selects the hook or asks for a full run: a hook is skipped only when the config shows that no touched
//! path concerns it.

use std::collections::BTreeSet;

use regex::Regex;
use serde::Serialize;
use yaml_rust2::Yaml;

use crate::flow::Zones;
use crate::yaml;

mod narrow;
mod types;
mod zones;

pub use narrow::{Manifest, Narrowed};

/// The config files of a hook runner, by name.
const CONFIG_NAMES: [&str; 3] = [
    ".pre-commit-config.yaml",
    ".pre-commit-config.yml",
    "prek.toml",
];

/// Paths that force a full run, before the repo's `[select] full-on`: `prek.toml`, `dev-flow.toml`, the list of
/// submodules and lockfiles. Root `.pre-commit-config.ya?ml` is handled by [`redefined_hooks`] when `base_config`
/// is present.
const FULL_ON: [&str; 2] = [
    r"(^|/)(prek\.toml|dev-flow\.toml|\.gitmodules)$",
    r"(^|/)(Cargo\.lock|uv\.lock|poetry\.lock|pdm\.lock|Pipfile\.lock|pixi\.lock|conda-lock\.yml|package-lock\.json|npm-shrinkwrap\.json|pnpm-lock\.yaml|yarn\.lock|bun\.lockb?|deno\.lock|Gemfile\.lock|composer\.lock|go\.sum|flake\.lock|Podfile\.lock|pubspec\.lock|gradle\.lockfile|\.terraform\.lock\.hcl)$",
];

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
    /// The text of the hook config at the merge base, `None` when not read or absent.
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
    /// `[select.narrow] cargo`: the ids of the hooks to narrow to workspace packages.
    pub narrow: &'a [String],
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
    /// Hooks that need only some workspace packages; the commands run them whole.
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

fn is_root_hook_config(path: &str) -> bool {
    path == ".pre-commit-config.yaml" || path == ".pre-commit-config.yml"
}

fn is_hook_config_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == ".pre-commit-config.yaml" || name == ".pre-commit-config.yml"
}

struct RawHook<'a> {
    id: String,
    repo: yaml_rust2::yaml::Hash,
    hook: &'a yaml_rust2::yaml::Hash,
}

fn raw_hooks<'a>(
    root: &'a yaml_rust2::yaml::Hash,
    bad: &impl Fn() -> String,
) -> Result<Vec<RawHook<'a>>, String> {
    let repos_key = Yaml::String("repos".to_owned());
    let hooks_key = Yaml::String("hooks".to_owned());
    let id_key = Yaml::String("id".to_owned());
    let repos = root
        .get(&repos_key)
        .and_then(Yaml::as_vec)
        .ok_or_else(bad)?;
    let mut out = Vec::new();
    for repo_node in repos {
        let repo_map = repo_node.as_hash().ok_or_else(bad)?;
        let listed = repo_map
            .get(&hooks_key)
            .and_then(Yaml::as_vec)
            .ok_or_else(bad)?;
        let mut repo_meta = repo_map.clone();
        repo_meta.remove(&hooks_key);
        for hook_node in listed {
            let hook_map = hook_node.as_hash().ok_or_else(bad)?;
            let id = hook_map
                .get(&id_key)
                .and_then(Yaml::as_str)
                .ok_or_else(bad)?;
            out.push(RawHook {
                id: id.to_owned(),
                repo: repo_meta.clone(),
                hook: hook_map,
            });
        }
    }
    Ok(out)
}

/// The hook ids added or modified in `new_text` compared to `base_text`, or why a full run is needed.
fn redefined_hooks(base_text: &str, new_text: &str) -> Result<BTreeSet<String>, String> {
    let bad_base = || "the base hook config cannot be read".to_owned();
    let bad_new = || "the hook config cannot be read".to_owned();
    let old_doc = yaml::parse(base_text).ok_or_else(bad_base)?;
    let new_doc = yaml::parse(new_text).ok_or_else(bad_new)?;
    let old_root = old_doc.as_hash().ok_or_else(bad_base)?;
    let new_root = new_doc.as_hash().ok_or_else(bad_new)?;
    let repos_key = Yaml::String("repos".to_owned());
    let top_differs = old_root
        .iter()
        .any(|(k, v)| *k != repos_key && new_root.get(k) != Some(v))
        || new_root
            .iter()
            .any(|(k, v)| *k != repos_key && old_root.get(k) != Some(v));
    if top_differs {
        return Err("top-level hook config changed".to_owned());
    }
    let old_hooks = raw_hooks(old_root, &bad_base)?;
    let new_hooks = raw_hooks(new_root, &bad_new)?;
    let mut redefined = BTreeSet::new();
    for new_hook in new_hooks {
        let unchanged = old_hooks.iter().any(|old_hook| {
            old_hook.id == new_hook.id
                && old_hook.repo == new_hook.repo
                && old_hook.hook == new_hook.hook
        });
        if !unchanged {
            redefined.insert(new_hook.id);
        }
    }
    Ok(redefined)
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
    if let Some(change) = request.changes.iter().find(|change| {
        is_hook_config_name(&change.path)
            && (!is_root_hook_config(&change.path) || request.base_config.is_none())
    }) {
        return Some(format!("full-on: {}", change.path));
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
        ..Selection::default()
    }
}

/// The answer for hooks judged one by one; hooks of one id count as one, and the surest verdict wins.
fn selective(request: &Request<'_>, config: &Config, redefined: &BTreeSet<String>) -> Selection {
    let scoped: Vec<(&Hook, &str, Verdict)> = config
        .hooks
        .iter()
        .filter_map(|hook| {
            let stage = slot(hook, request.stages)?;
            let found = if redefined.contains(&hook.id) {
                Verdict::Selected("redefined in hook config".to_owned())
            } else {
                verdict(config, hook, request.changes)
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
    let mut cleared = zones::cleared(request, &scoped);
    cleared.retain(|id| !redefined.contains(id));
    if request.zones.enforce {
        out.selected.retain(|picked| !cleared.contains(&picked.id));
        out.unknown.retain(|picked| !cleared.contains(&picked.id));
    } else {
        out.would_skip = cleared
            .into_iter()
            .filter(|id| known(&out.selected, id) || known(&out.unknown, id))
            .collect();
    }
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
    let command = commands(request.runner, request.stages, &picked);
    out.narrowed = narrow::narrowed(
        request,
        out.selected
            .iter()
            .chain(&out.unknown)
            .map(|p| p.id.as_str()),
    );
    out.skipped = skipped;
    out.command = command;
    out
}

/// Name the hooks the changes need.
#[must_use]
pub fn select(request: &Request<'_>) -> Selection {
    let Some(new_text) = request.config else {
        let reason = request
            .full
            .clone()
            .unwrap_or_else(|| "there is no hook config".to_owned());
        return full(request, None, reason);
    };
    let read = config(new_text).and_then(|config| {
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
    let reason = request
        .full
        .clone()
        .or_else(|| full_reason(request))
        .or_else(|| odd_id(&config.hooks));
    if let Some(reason) = reason {
        return full(request, Some(&config.hooks), reason);
    }
    let root_changed = request
        .changes
        .iter()
        .any(|change| is_root_hook_config(&change.path));
    let redefined = match (root_changed, request.base_config) {
        (true, Some(base_text)) => match redefined_hooks(base_text, new_text) {
            Ok(ids) => ids,
            Err(why) => return full(request, Some(&config.hooks), why),
        },
        _ => BTreeSet::new(),
    };
    selective(request, &config, &redefined)
}

#[cfg(test)]
mod tests;
