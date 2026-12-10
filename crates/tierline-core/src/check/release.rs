//! `release`: a deployed repo releases, smokes and tags deployments; a tagged one has a release that tags.

use std::collections::BTreeMap;

use serde_json::Value;

use super::repo::Repo;
use super::tiers::{all_recipes, body_lines};
use super::{Finding, State};
use crate::pattern::{Pattern, compile};

const RULE: &str = "release";
const DEPLOYED: [&str; 4] = ["web-app", "bot", "client-app", "static-site"];

static RELEASE_NAME: Pattern =
    Pattern::new(|| compile(r"(?:^|-|::)(?:release|promote|rel)(?:-|$)"));
static SMOKE_NAME: Pattern = Pattern::new(|| compile(r"(?:^|-|::)smoke(?:-|$)"));
static SCRIPT_FILE: Pattern = Pattern::new(|| compile(r"\.(?:sh|py)$"));
static GIT_TAG: Pattern = Pattern::new(|| compile(r"\bgit(?: -C \S+)? tag\b"));
/// A `git tag` followed by one of these only reads tags.
static TAG_QUERY: Pattern =
    Pattern::new(|| compile(r"^ +(?:-l\b|--list|--points-at|--contains|--sort|--merged)"));
static OTHER_TAGGERS: Pattern = Pattern::new(|| {
    compile(
        r#"["']git["'], *["']tag["'], *["']-[as]|\bgh release create\b|\bcargo release\b|release-plz|action-gh-release"#,
    )
});

/// Whether the text creates a version tag.
fn tags_version(text: &str) -> bool {
    OTHER_TAGGERS.is_match(text)
        || GIT_TAG.find_iter(text).any(|found| {
            text.get(found.end()..)
                .is_some_and(|rest| !TAG_QUERY.is_match(rest))
        })
}

/// A recipe's lines and the text of the repo's scripts they call.
fn recipe_text(repo: &Repo<'_>, recipe: &Value) -> String {
    let lines = body_lines(recipe);
    let mut texts = lines.clone();
    texts.extend(
        lines
            .iter()
            .flat_map(|line| line.split_whitespace())
            .filter(|word| SCRIPT_FILE.is_match(word.trim_matches(['"', '\''])))
            .filter_map(|word| repo.checkout.script(word.trim_matches(['"', '\'']))),
    );
    texts.join("\n")
}

fn deployed(repo: &Repo<'_>, recipes: &BTreeMap<String, &Value>) -> Vec<Finding> {
    let mut out = Vec::new();
    let kind = &repo.kind;
    if !recipes.keys().any(|name| RELEASE_NAME.is_match(name)) {
        out.push(Finding::fail(
            RULE,
            format!("a {kind} has no release recipe (`just release`)"),
        ));
    }
    if !recipes.keys().any(|name| SMOKE_NAME.is_match(name)) {
        out.push(Finding::fail(
            RULE,
            format!("a {kind} has no smoke recipe (`just smoke`)"),
        ));
    }
    let (code, tags) = repo.checkout.git(&["tag", "-l", "deploy-*"]);
    if code != 0 {
        out.push(Finding::unknown(RULE, "tags cannot be read"));
    } else if tags.trim().is_empty() {
        out.push(Finding::fail(RULE, format!("a {kind} has no deploy-* tag")));
    }
    out
}

pub(super) fn check(repo: &Repo<'_>) -> Vec<Finding> {
    if repo.kind.is_empty() {
        return vec![Finding::unknown(
            RULE,
            "no repo kind, so the release rules are not asked",
        )];
    }
    if repo.kind == "notes" {
        return vec![Finding::new(RULE, State::NotApplicable, "ships nothing")];
    }
    let Some(dump) = &repo.dump else {
        return vec![Finding::unknown(
            RULE,
            "the justfile cannot be parsed (is `just` installed?)",
        )];
    };
    let mut recipes = BTreeMap::new();
    all_recipes(dump, "", &mut recipes);
    if DEPLOYED.contains(&repo.kind.as_str()) {
        let out = deployed(repo, &recipes);
        return if out.is_empty() {
            vec![Finding::ok(RULE, "")]
        } else {
            out
        };
    }
    // Any recipe that tags counts, whatever its name; a workflow that publishes counts only beside a release recipe.
    let named = recipes.keys().any(|name| RELEASE_NAME.is_match(name));
    let tags = recipes
        .values()
        .any(|recipe| tags_version(&recipe_text(repo, recipe)))
        || (named && repo.workflows.iter().any(|w| tags_version(&w.text)));
    if tags {
        vec![Finding::ok(RULE, "")]
    } else {
        vec![Finding::fail(
            RULE,
            format!("a {} has no release recipe that tags vX.Y.Z", repo.kind),
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creating_a_tag_counts_and_listing_one_does_not() {
        for text in [
            "git tag v1",
            "git -C x tag -a v1 -m x",
            "git tag --list x && git tag v2",
            r#"["git", "tag", "-a", v]"#,
            "gh release create v1",
            "cargo release patch",
            "uses: softprops/action-gh-release@x",
        ] {
            assert!(tags_version(text), "{text}");
        }
        for text in [
            "git tag --list 'v*'",
            "git tag -l",
            "git tag  --points-at HEAD",
            "git tags",
            "echo",
        ] {
            assert!(!tags_version(text), "{text}");
        }
    }
}
