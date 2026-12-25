//! `pins-fresh`: the pins of this tool against a latest version the caller supplies, so the check stays offline.
//! It reads `tool` of `dev-flow.toml`, the hook config (`additional_dependencies`, the `rev` of this tool's hook
//! repo) and the workflows.

use std::collections::BTreeSet;

use yaml_rust2::Yaml;

use super::repo::{CONFIGS, Repo, WORKFLOWS};
use super::{Finding, State};
use crate::PACKAGE;
use crate::pattern::{Pattern, compile};
use crate::yaml;

const RULE: &str = "pins-fresh";

static PIN: Pattern = Pattern::new(|| compile(r"\bevocaslab-tierline(?:==|@)([0-9A-Za-z.+-]+)"));
static HOOK_REPO: Pattern =
    Pattern::new(|| compile(r"github\.com[:/]evocaslab/tierline(?:\.git)?/?$"));

/// The three numbers of a release version, `X.Y.Z` or `vX.Y.Z`; `None` for anything else.
#[must_use]
pub fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut next = || {
        parts
            .next()
            .filter(|part| part.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|part| part.parse::<u64>().ok())
    };
    let found = [next()?, next()?, next()?];
    parts.next().is_none().then_some(found)
}

/// The version after `# frozen:` on the line of a SHA `rev`.
fn frozen<'a>(config: &'a str, rev: &str) -> Option<&'a str> {
    config
        .lines()
        .filter(|line| line.contains(rev))
        .find_map(|line| line.split_once("frozen:"))
        .and_then(|(_, after)| after.split_whitespace().next())
}

/// Each pin as (where it is, the version text), without repeats.
fn pins(repo: &Repo<'_>) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    if let Some(Ok(file)) = &repo.flow
        && !file.tool.is_empty()
    {
        out.insert(("dev-flow.toml".to_owned(), file.tool.clone()));
    }
    let config = CONFIGS.into_iter().find(|path| repo.checkout.is_file(path));
    if let (Some(path), Some(data)) = (config, &repo.config) {
        for hook in repo.hooks() {
            for item in yaml::items(yaml::get(hook, "additional_dependencies")) {
                let item = yaml::text(Some(item));
                if let Some(found) = PIN.captures(&item) {
                    out.insert((path.to_owned(), found[1].to_owned()));
                }
            }
        }
        let text = repo.checkout.read(path).unwrap_or_default();
        for entry in yaml::items(yaml::get(data, "repos")) {
            let url = yaml::text(yaml::get(entry, "repo"));
            let rev = yaml::get(entry, "rev").and_then(Yaml::as_str);
            if let Some(rev) = rev.filter(|_| HOOK_REPO.is_match(&url)) {
                let pinned = frozen(&text, rev).unwrap_or(rev);
                out.insert((path.to_owned(), pinned.to_owned()));
            }
        }
    }
    for flow in &repo.workflows {
        for line in flow
            .text
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
        {
            for found in PIN.captures_iter(line) {
                out.insert((format!("{WORKFLOWS}/{}", flow.file), found[1].to_owned()));
            }
        }
    }
    out
}

/// The first part in which `pinned` is older than `latest`; `None` when it is not older.
fn behind(pinned: [u64; 3], latest: [u64; 3]) -> Option<&'static str> {
    if pinned >= latest {
        None
    } else if pinned[0] != latest[0] {
        Some("major")
    } else if pinned[1] != latest[1] {
        Some("minor")
    } else {
        Some("patch")
    }
}

pub(super) fn check(repo: &Repo<'_>, latest: &str) -> Vec<Finding> {
    if latest.is_empty() {
        return vec![Finding::new(
            RULE,
            State::NotApplicable,
            "no latest version given (--latest)",
        )];
    }
    let Some(wanted) = version(latest) else {
        return vec![Finding::unknown(
            RULE,
            format!("`{latest}` is not an X.Y.Z version"),
        )];
    };
    if matches!(repo.flow, Some(Err(_))) {
        return vec![Finding::unknown(
            RULE,
            "dev-flow.toml is refused, so its pin is not known",
        )];
    }
    let pins = pins(repo);
    if pins.is_empty() {
        return vec![Finding::new(
            RULE,
            State::NotApplicable,
            format!("no pin of {PACKAGE}"),
        )];
    }
    let mut out: Vec<Finding> = pins
        .iter()
        .filter_map(|(place, pinned)| match version(pinned) {
            None => Some(Finding::unknown(
                RULE,
                format!("{place} pins `{pinned}`, which is not an X.Y.Z version"),
            )),
            Some(found) => behind(found, wanted).map(|part| {
                Finding::fail(
                    RULE,
                    format!("behind: {part}: {place} pins {pinned}, latest is {latest}"),
                )
            }),
        })
        .collect();
    if out.is_empty() {
        out.push(Finding::ok(RULE, latest));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[test]
    fn only_release_versions_are_read() {
        assert_eq!(version("0.6.0"), Some([0, 6, 0]));
        assert_eq!(version("v1.2.30"), Some([1, 2, 30]));
        for text in ["", "1.2", "1.2.3.4", "1.2.3rc1", "latest", "1.+2.3"] {
            assert_eq!(version(text), None, "{text}");
        }
    }

    #[rstest]
    #[case::older_major([0, 6, 0], [1, 0, 0], Some("major"))]
    #[case::older_minor([0, 6, 9], [0, 7, 0], Some("minor"))]
    #[case::older_patch([0, 6, 0], [0, 6, 1], Some("patch"))]
    #[case::same_version([0, 6, 0], [0, 6, 0], None)]
    #[case::pinned_is_newer([1, 0, 0], [0, 9, 9], None)]
    fn the_first_older_part_is_named(
        #[case] pinned: [u64; 3],
        #[case] latest: [u64; 3],
        #[case] part: Option<&str>,
    ) {
        assert_eq!(behind(pinned, latest), part, "{pinned:?} {latest:?}");
    }

    #[test]
    fn a_frozen_rev_gives_its_version() {
        let config = "  rev: abc123  # frozen: v0.5.0\n";
        assert_eq!(frozen(config, "abc123"), Some("v0.5.0"));
        assert_eq!(frozen("  rev: abc123\n", "abc123"), None);
    }
}
