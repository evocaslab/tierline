//! `release`: a deployed repo releases, smokes and tags deployments; a tagged one has a release that tags.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::repo::Repo;
use super::tiers::{all_recipes, recipe_lines};
use super::{Finding, State};
use crate::pattern::{Pattern, compile};

const RULE: &str = "release";
const DEPLOYED: [&str; 4] = ["web-app", "bot", "client-app", "static-site"];

static RELEASE_NAME: Pattern =
    Pattern::new(|| compile(r"(?:^|-|::)(?:release|promote|rel)(?:-|$)"));
static SMOKE_NAME: Pattern = Pattern::new(|| compile(r"(?:^|-|::)smoke(?:-|$)"));
static SCRIPT_FILE: Pattern = Pattern::new(|| compile(r"\.(?:sh|py)$"));
static GIT_TAG: Pattern = Pattern::new(|| compile(r"\bgit(?: -C \S+)? tag\b"));
/// A `git tag` that creates nothing: it is followed by no argument (a listing), or by an option that only reads
/// or deletes tags.
static TAG_QUERY: Pattern = Pattern::new(|| {
    compile(concat!(
        // a quote right after `tag` closes a quoted command; after a space it opens an argument
        r#"^(?:["']|[ \t]*(?:$|[|;&)`#\r\n]|\d?[<>])"#,
        r"|[ \t]+(?:-[ldv]\b|-n\d*\b|--(?:delete|verify|list|points-at|contains|no-contains|sort|merged|no-merged|column|format)\b))",
    ))
});
/// A recipe that a line starts.
static JUST_CALL: Pattern = Pattern::new(|| compile(r"\bjust\s+([\w:-]+)"));
static SEPARATOR: Pattern = Pattern::new(|| compile(r"&&|;"));
/// A command that checks something: a gate or check recipe or script, a hook run, a test run.
static CHECKS: Pattern = Pattern::new(|| {
    compile(concat!(
        r"\bjust\s+(?:(?:[\w:-]*[-_:])?(?:check|gate|test|passed|verify|lint)s?(?:[-_:][\w:-]*)?|ci)",
        r#"(?:$|[\s"';&|)}])"#,
        r"|\b(?:gate|check|verify|test)s?(?:[-_][\w-]*)?\.(?:sh|py)\b",
        r"|\b(?:prek|pre-commit)(?:@\S+)?\s+run\b",
        r"|\btierline(?:@\S+)?\s+(?:run|record\s+check)\b",
        r"|\bcargo\s+(?:nextest|test|clippy)\b|\bpytest\b|\bmake\s+(?:check|test)\b",
        r"|\bgh\s+pr\s+checks\b.*--watch\b",
        r"|\b(?:npm|pnpm|yarn)\s+(?:run\s+)?(?:test|check)\b",
    ))
});
/// The start of a command that only says something.
static SAYS: Pattern =
    Pattern::new(|| compile(r"^[@\s{-]*(?:#|(?:echo|printf|die|fail|refuse|abort)\b)"));
/// The start of a here-document; `<<<` is a here-string.
static HEREDOC: Pattern = Pattern::new(|| compile(r#"(?:^|[^<])<<-?\s*["']?([A-Za-z_]\w*)"#));
static DEPENDENCY_CHECK: Pattern = Pattern::new(|| {
    compile(r"(?:^|[-_:])(?:check|gate|test|passed|verify|lint)s?(?:$|[-_:])|^ci$")
});
/// What follows `||` to let a failed command pass.
static SWALLOWED: Pattern = Pattern::new(|| compile(r"^\s*(?:(?:true|echo|printf)\b|:(?:\s|$))"));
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
    let lines = recipe_lines(recipe);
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

/// A shell line without the comment that ends it.
fn without_comment(line: &str) -> &str {
    let open = |before: &str, quote: char| before.matches(quote).count() % 2 == 1;
    line.match_indices('#')
        .map(|(at, _)| line.split_at(at).0)
        .find(|before| {
            (before.is_empty() || before.ends_with([' ', '\t']))
                && !open(before, '"')
                && !open(before, '\'')
        })
        .unwrap_or(line)
}

/// A script's lines without the text of its here-documents, which only a shell script has.
fn script_lines(path: &str, text: &str) -> Vec<String> {
    let shell = !std::path::Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("py"));
    let mut end: Option<String> = None;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(word) = &end {
            if line.trim() == word {
                end = None;
            }
            continue;
        }
        end = HEREDOC
            .captures(without_comment(line))
            .filter(|_| shell)
            .and_then(|found| found.get(1))
            .map(|word| word.as_str().to_owned());
        out.push(line.to_owned());
    }
    out
}

/// The recipes a recipe depends on, by their full names: `just` writes one of the same module without `mod::`.
fn dependencies_of(recipes: &BTreeMap<String, &Value>, name: &str, recipe: &Value) -> Vec<String> {
    let module = name.rfind("::").and_then(|at| name.get(..at + 2));
    recipe["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["recipe"].as_str())
        .map(|needed| {
            module
                .map(|module| format!("{module}{needed}"))
                .filter(|full| recipes.contains_key(full))
                .unwrap_or_else(|| needed.to_owned())
        })
        .collect()
}

/// What a recipe runs, in order: what it depends on, its lines with the repo's scripts they call in place, then
/// what runs after it. A dependency named after a check is written as a call of it.
fn run_order(
    repo: &Repo<'_>,
    recipes: &BTreeMap<String, &Value>,
    name: &str,
    seen: &mut BTreeSet<String>,
    out: &mut Vec<String>,
) {
    let Some(recipe) = recipes.get(name) else {
        return;
    };
    if !seen.insert(name.to_owned()) {
        return;
    }
    let priors = usize::try_from(recipe["priors"].as_u64().unwrap_or_default()).unwrap_or_default();
    let dependencies = dependencies_of(recipes, name, recipe);
    let depend = |name: &str, seen: &mut BTreeSet<String>, out: &mut Vec<String>| {
        if DEPENDENCY_CHECK.is_match(name) {
            out.push(format!("just {name}"));
        }
        run_order(repo, recipes, name, seen, out);
    };
    for name in dependencies.iter().take(priors) {
        depend(name, seen, out);
    }
    // each command of a line is followed by what it runs, before the next command of that line
    for line in recipe_lines(recipe) {
        if is_comment(&line) {
            continue;
        }
        for command in SEPARATOR.split(&line) {
            let scripts: Vec<Vec<String>> = command
                .split_whitespace()
                .map(|word| word.trim_matches(['"', '\'']))
                .filter(|word| SCRIPT_FILE.is_match(word))
                .filter_map(|word| {
                    let text = repo.checkout.script(word)?;
                    Some(script_lines(word, &text))
                })
                .collect();
            out.push(command.to_owned());
            out.extend(scripts.into_iter().flatten());
            // a check counts as the line that calls it, whose failure may be ignored there
            for name in started_by(command)
                .iter()
                .filter(|name| !DEPENDENCY_CHECK.is_match(name))
            {
                run_order(repo, recipes, name, seen, out);
            }
        }
    }
    for name in dependencies.iter().skip(priors) {
        depend(name, seen, out);
    }
}

fn is_comment(line: &str) -> bool {
    line.trim_start()
        .trim_start_matches(['@', '-'])
        .trim_start()
        .starts_with('#')
}

/// The recipes a line starts with `just`, none for a line that only says something.
fn started_by(line: &str) -> Vec<String> {
    if is_comment(line) || SAYS.is_match(line) {
        return Vec::new();
    }
    JUST_CALL
        .captures_iter(line)
        .filter_map(|found| found.get(1))
        .map(|name| name.as_str().to_owned())
        .collect()
}

/// The names of the recipes that another one depends on or starts.
fn helpers(recipes: &BTreeMap<String, &Value>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (name, recipe) in recipes {
        out.extend(dependencies_of(recipes, name, recipe));
        out.extend(
            recipe_lines(recipe)
                .iter()
                .flat_map(|line| started_by(line)),
        );
    }
    out
}

/// The recipes that tag with no check before the tag. A release recipe is judged, and any other that none
/// depends on or starts: a helper is judged inside the recipe that runs it.
fn unchecked_tags(repo: &Repo<'_>, recipes: &BTreeMap<String, &Value>) -> Vec<Finding> {
    let mut out = Vec::new();
    let helpers = helpers(recipes);
    for name in recipes
        .keys()
        .filter(|name| RELEASE_NAME.is_match(name) || !helpers.contains(*name))
    {
        let mut lines = Vec::new();
        run_order(repo, recipes, name, &mut BTreeSet::new(), &mut lines);
        // each command with whether its failure can stop the release
        let mut commands: Vec<(&str, bool)> = Vec::new();
        let chains = lines
            .iter()
            .filter(|line| !is_comment(line))
            .flat_map(|line| SEPARATOR.split(line));
        for chain in chains {
            let mut parts = chain.split("||").peekable();
            while let Some(part) = parts.next() {
                let lost = parts.peek().is_some_and(|next| SWALLOWED.is_match(next));
                if !SAYS.is_match(part) {
                    commands.push((part, !lost));
                }
            }
        }
        let Some(tag) = commands
            .iter()
            .position(|(command, _)| tags_version(command))
        else {
            continue;
        };
        let check = commands
            .iter()
            .position(|(command, stops)| *stops && CHECKS.is_match(command));
        let what = match check {
            Some(check) if check < tag => continue,
            Some(_) => "before its check",
            None => "with no check before it",
        };
        out.push(Finding::fail(RULE, format!("recipe `{name}` tags {what}")));
    }
    out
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
        let mut out = deployed(repo, &recipes);
        out.extend(unchecked_tags(repo, &recipes));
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
    if !tags {
        return vec![Finding::fail(
            RULE,
            format!("a {} has no release recipe that tags vX.Y.Z", repo.kind),
        )];
    }
    let out = unchecked_tags(repo, &recipes);
    if out.is_empty() {
        vec![Finding::ok(RULE, "")]
    } else {
        out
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
            "git tag v1 | cat",
            "git tag \"$v\"",
        ] {
            assert!(tags_version(text), "{text}");
        }
        for text in [
            "git tag --list 'v*'",
            "git tag -l",
            "git tag  --points-at HEAD",
            "git tags",
            "echo",
            "git tag",
            "git tag | tail -n 1",
            "latest=$(git tag)",
            "git tag; echo",
            "git tag > tags.txt",
            "git tag -n5",
            "git tag -d v1",
            "git tag --delete v1",
            "git tag -v v1",
            "git tag --verify v1",
        ] {
            assert!(!tags_version(text), "{text}");
        }
    }
}
