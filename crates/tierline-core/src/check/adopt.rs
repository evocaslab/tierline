//! Infer the existing tiers with the same inputs and stage rules as `check`.

use std::collections::BTreeMap;

use yaml_rust2::Yaml;

use super::repo::{CONFIGS, Repo};
use super::{Checkout, MODEL_DIR, Options, is_kind, tiers};
use crate::yaml;

/// Facts needed to adopt a repository without replacing its hook configuration.
#[derive(Debug)]
pub struct Adoption {
    /// The existing hook file.
    pub path: &'static str,
    /// The kind declared in the repository, defaulting to tool.
    pub kind: String,
    /// Existing commit-stage hooks, before adding the checker.
    pub commit_hooks: usize,
    /// First recognized landing recipe in preference order.
    pub landing: Option<&'static str>,
    /// Whether a hook with the checker id already exists.
    pub installed: bool,
    /// An append that adds exactly one repository, or none for manual installation.
    pub append: Option<String>,
    /// Whether the instructions link the flow page.
    pub has_page: bool,
    /// Whether the repository has a flow diagram.
    pub has_model: bool,
}

/// Match the list indentation, then prove that the appended item belongs to the root repos list.
fn append(text: &str, config: &Yaml, snippet: &str) -> Option<String> {
    if config.as_hash()?.iter().next_back()?.0.as_str()? != "repos" {
        return None;
    }
    let mut lines = text.lines().skip_while(|line| !line.starts_with("repos:"));
    let tail = lines.next()?.strip_prefix("repos:")?.trim();
    if !tail.is_empty() && !tail.starts_with('#') {
        return None;
    }
    let first = lines
        .map(str::trim_end)
        .find(|line| !line.is_empty() && !line.trim_start().starts_with('#'))?;
    let indent = first.strip_suffix(first.trim_start())?;
    first.trim_start().strip_prefix('-')?;
    let mut suffix = String::new();
    if !text.ends_with('\n') {
        suffix.push('\n');
    }
    for line in snippet.lines() {
        suffix.push_str(indent);
        suffix.push_str(line.strip_prefix("  ")?);
        suffix.push('\n');
    }
    let after = yaml::parse(&format!("{text}{suffix}"))?;
    let (added, original) = after["repos"].as_vec()?.split_last()?;
    let item = yaml::parse(snippet)?;
    let unchanged = original == config["repos"].as_vec()?.as_slice();
    (unchanged && item.as_vec()?.as_slice() == std::slice::from_ref(added)).then_some(suffix)
}

/// Inspect hooks and recipes. The snippet is a single YAML sequence item indented two spaces.
pub fn adoption(checkout: &dyn Checkout, snippet: &str) -> Result<Adoption, String> {
    let path = CONFIGS
        .into_iter()
        .find(|name| checkout.is_file(name))
        .ok_or("no pre-commit configuration found")?;
    let text = checkout.read_strict(path).ok_or("cannot read hooks")??;
    let repo = Repo::load(checkout, &Options::default());
    let config = repo.config.as_ref().ok_or("cannot parse hooks")?;
    let dump = repo.dump.as_ref().ok_or("cannot read recipes with just")?;
    let mut recipes = BTreeMap::new();
    tiers::all_recipes(dump, "", &mut recipes);
    let landing = ["q-check", "check", "gate", "ci"]
        .into_iter()
        .find(|name| recipes.contains_key(*name));
    let installed = repo
        .hooks()
        .iter()
        .any(|hook| yaml::text(yaml::get(hook, "id")) == "dev-flow");
    Ok(Adoption {
        path,
        kind: if is_kind(&repo.kind) {
            repo.kind.clone()
        } else {
            "tool".to_owned()
        },
        commit_hooks: tiers::commit_hooks(&repo),
        landing,
        installed,
        append: append(&text, config, snippet),
        has_page: repo.agents.is_some_and(|page| page.contains("dev-flow.md")),
        has_model: checkout.is_file(&format!("{MODEL_DIR}/atlas.yaml")),
    })
}
