//! The checkout's files, read once.

use yaml_rust2::Yaml;

use super::{Checkout, Options, is_kind};
use crate::flow::{self, FlowFile};
use crate::pattern::{Pattern, compile};
use crate::yaml;

pub(super) const CONFIGS: [&str; 2] = [".pre-commit-config.yaml", ".pre-commit-config.yml"];
pub(super) const WORKFLOWS: &str = ".github/workflows";

static KIND_LINE: Pattern =
    Pattern::new(|| compile(r"(?m)^[ \t]*(?:[-*] )?`?dev-flow:[ \t]*([\w-]+)`?[ \t]*\.?[ \t]*$"));

/// One workflow file as the rules read it.
#[derive(Debug)]
pub(super) struct Workflow {
    pub file: String,
    pub name: String,
    pub events: Vec<String>,
    /// (job id, job name)
    pub jobs: Vec<(String, String)>,
    pub text: String,
    pub data: Yaml,
}

impl Workflow {
    fn read(file: String, text: String) -> Self {
        let data = yaml::parse(&text).unwrap_or(Yaml::Null);
        let on = yaml::get(&data, "on");
        let events = match on {
            Some(Yaml::String(event)) => vec![event.clone()],
            Some(Yaml::Array(list)) => list.iter().map(|e| yaml::text(Some(e))).collect(),
            Some(Yaml::Hash(map)) => map.keys().map(|e| yaml::text(Some(e))).collect(),
            _ => Vec::new(),
        };
        let jobs = yaml::get(&data, "jobs")
            .and_then(Yaml::as_hash)
            .map_or_else(Vec::new, |map| {
                map.iter()
                    .map(|(key, job)| {
                        let id = yaml::text(Some(key));
                        let name = yaml::text(yaml::get(job, "name"));
                        let name = if name.is_empty() { id.clone() } else { name };
                        (id, name)
                    })
                    .collect()
            });
        let name = yaml::text(yaml::get(&data, "name"));
        let name = if name.is_empty() {
            stem(&file).to_owned()
        } else {
            name
        };
        Self {
            file,
            name,
            events,
            jobs,
            text,
            data,
        }
    }
}

/// A file name without its last extension.
pub(super) fn stem(file: &str) -> &str {
    file.rsplit_once('.')
        .map_or(file, |(stem, _)| if stem.is_empty() { file } else { stem })
}

/// A checkout with what the rules need of it.
pub(super) struct Repo<'a> {
    pub checkout: &'a dyn Checkout,
    pub agents: Option<String>,
    /// `None`: no config, or it does not parse.
    pub config: Option<Yaml>,
    /// `None`: the justfile cannot be parsed.
    pub dump: Option<serde_json::Value>,
    pub workflows: Vec<Workflow>,
    /// `""` when neither the repo, the caller nor the registry says.
    pub kind: String,
    /// What the options, `dev-flow.toml` or AGENTS.md say.
    pub named_kind: String,
    /// `None` without a `dev-flow.toml`.
    pub flow: Option<Result<FlowFile, flow::FlowError>>,
}

/// The dev-flow kind of a registry's kind mark.
fn registry_kind(mark: &str) -> &'static str {
    match mark {
        "library" => "library",
        "cli" => "tool",
        "desktop-app" => "desktop-app",
        "web-app" => "web-app",
        "static-site" => "static-site",
        "template" | "docs" | "notes" | "infra" | "other" => "notes",
        _ => "",
    }
}

impl<'a> Repo<'a> {
    pub fn load(checkout: &'a dyn Checkout, options: &Options) -> Self {
        let agents = checkout.read("AGENTS.md");
        let flow = checkout.read_strict(flow::FILE).map(|read| {
            read.map_err(|why| flow::FlowError::Unreadable(why.replace('\n', " ")))
                .and_then(|text| flow::parse(&text))
        });
        let filed = match &flow {
            Some(Ok(file)) => file.kind.clone(),
            _ => String::new(),
        };
        let line = match (&flow, &agents) {
            (Some(Err(_)), _) | (_, None) => String::new(),
            (_, Some(text)) => KIND_LINE
                .captures(text)
                .map_or_else(String::new, |found| found[1].to_owned()),
        };
        let named_kind = [options.kind.as_str(), &filed, &line]
            .into_iter()
            .find(|k| !k.is_empty())
            .unwrap_or_default()
            .to_owned();
        let kind = if is_kind(&named_kind) {
            named_kind.clone()
        } else {
            registry_kind(&options.registry_kind).to_owned()
        };
        let workflows = checkout
            .files_in(WORKFLOWS)
            .into_iter()
            .filter(|name| {
                std::path::Path::new(name)
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.starts_with('y') && e.ends_with("ml"))
            })
            .map(|name| {
                let text = checkout
                    .read(&format!("{WORKFLOWS}/{name}"))
                    .unwrap_or_default();
                Workflow::read(name, text)
            })
            .collect();
        let config = CONFIGS
            .into_iter()
            .find(|path| checkout.is_file(path))
            .and_then(|path| yaml::parse(&checkout.read(path).unwrap_or_default()));
        Self {
            checkout,
            agents,
            config,
            dump: checkout.just_dump(),
            workflows,
            kind,
            named_kind,
            flow,
        }
    }

    /// Every hook of the prek config, in order.
    pub fn hooks(&self) -> Vec<&Yaml> {
        self.config.as_ref().map_or_else(Vec::new, |config| {
            yaml::items(yaml::get(config, "repos"))
                .iter()
                .flat_map(|repo| yaml::items(yaml::get(repo, "hooks")))
                .collect()
        })
    }

    /// The `default_stages` of the prek config.
    pub fn default_stages(&self) -> Vec<String> {
        self.config.as_ref().map_or_else(Vec::new, |config| {
            yaml::items(yaml::get(config, "default_stages"))
                .iter()
                .map(|s| yaml::text(Some(s)))
                .collect()
        })
    }
}
