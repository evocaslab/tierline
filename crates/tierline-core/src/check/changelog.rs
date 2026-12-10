//! `changelog`: a changelog rule exists and, against a base, a user-visible change has an entry.

use super::repo::Repo;
use super::{Finding, State};
use crate::pattern::{Pattern, compile};

const RULE: &str = "changelog";

static SOURCE_PATH: Pattern = Pattern::new(|| compile(r"(?:^|/)src/"));
static TEST_PATH: Pattern = Pattern::new(|| {
    compile(r"(?:^|/)(?:tests?|__tests__)/|(?:^|/)test_|[._](?:test|spec)\.\w+$|\.md$")
});
static ENTRY_PATH: Pattern = Pattern::new(|| {
    compile(r"(?:^|/)(?:changes|changelog\.d|docs/changelog)/[^/]+|(?:^|/)CHANGELOG\.md$")
});
static ENTRY_LINE: Pattern = Pattern::new(|| compile(r"(?im)^\+?[ \t]*changelog:[ \t]*\S"));
static CHANGELOG_RULE: Pattern = Pattern::new(|| compile(r"(?i)change ?log|\bchanges/"));

fn missing_entry(repo: &Repo<'_>, base: &str) -> Option<Finding> {
    let both = format!("{base}...HEAD");
    let (code, out) = repo.checkout.git(&["diff", "--name-only", &both]);
    if code != 0 {
        return Some(Finding::unknown(
            RULE,
            format!("the diff against {base} cannot be read"),
        ));
    }
    let paths: Vec<&str> = out.lines().collect();
    let visible = paths
        .iter()
        .find(|p| SOURCE_PATH.is_match(p) && !TEST_PATH.is_match(p))?;
    if paths.iter().any(|p| ENTRY_PATH.is_match(p)) {
        return None;
    }
    let range = format!("{base}..HEAD");
    let (log_code, messages) = repo.checkout.git(&["log", "--format=%B", &range]);
    // an item page's `changelog:` line
    let (diff_code, pages) = repo.checkout.git(&["diff", &both, "--", "*.md"]);
    if log_code != 0 || diff_code != 0 {
        return Some(Finding::unknown(
            RULE,
            format!("the commits since {base} cannot be read"),
        ));
    }
    let added: Vec<&str> = pages.lines().filter(|line| line.starts_with('+')).collect();
    if ENTRY_LINE.is_match(&messages) || ENTRY_LINE.is_match(&added.join("\n")) {
        return None;
    }
    Some(Finding::fail(
        RULE,
        format!(
            "a user-visible change ({visible}) has no changelog entry: add a changes/ fragment or a `changelog:` \
             line (`changelog: none` for an internal change)"
        ),
    ))
}

pub(super) fn check(repo: &Repo<'_>, base: &str) -> Vec<Finding> {
    if repo.kind == "notes" {
        return vec![Finding::new(RULE, State::NotApplicable, "ships nothing")];
    }
    let mut out = Vec::new();
    if !CHANGELOG_RULE.is_match(repo.agents.as_deref().unwrap_or_default()) {
        out.push(Finding::fail(RULE, "AGENTS.md has no changelog rule"));
    }
    if !base.is_empty() {
        out.extend(missing_entry(repo, base));
    }
    if out.is_empty() {
        let said = if base.is_empty() {
            "rule present; no base, no change judged"
        } else {
            ""
        };
        out.push(Finding::ok(RULE, said));
    }
    out
}
