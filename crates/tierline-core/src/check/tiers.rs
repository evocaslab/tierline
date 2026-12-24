//! `tiers`: T0 to T4 in AGENTS.md name things that exist, and no e2e run is in the landing gate.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use yaml_rust2::Yaml;

use super::repo::{Repo, WORKFLOWS, stem};
use super::{Finding, State};
use crate::pattern::{Pattern, compile};
use crate::yaml;

const RULE: &str = "tiers";
static TIER_TOKEN: Pattern = Pattern::new(|| compile(r"\bT([0-4])\b"));
static TIER_RANGE: Pattern = Pattern::new(|| compile(r"\bT[0-4](?: to |-|\.\.| through )T[0-4]\b"));
static NEW_BLOCK: Pattern = Pattern::new(|| compile(r"^[ \t]*(?:[-*] |\d+\. |#|\|)"));
static SPAN: Pattern = Pattern::new(|| compile(r"`([^`]+)`"));
static SAYS_NONE: Pattern = Pattern::new(|| {
    compile(
        r"(?i)\bnone\b|\bnot set up\b|\bdo(?:es)? not run\b|\bno (?:CI|scheduled|workflow|timer|nightly)\b",
    )
});
static NONE_BEFORE: Pattern = Pattern::new(|| compile(r"(?i)\bno (?:scheduled )?$"));
/// An e2e run by its name, the Playwright command, or a script named after Playwright (`playwright-hook.sh`).
static E2E: Pattern = Pattern::new(|| {
    compile(
        r"(?i)\be2e\b|\bplaywright test\b|\bplaywright(?:[-_](?:hook|run|e2e|tests?))?\.(?:sh|py|mjs|js|ts)\b",
    )
});
static SEPARATOR: Pattern = Pattern::new(|| compile(r"&&|\|\||;"));
static E2E_SKIPPED: Pattern = Pattern::new(|| compile(r"(?i)skip|E2E=0|no-e2e"));

/// The blocks of a page: split at blank lines and before list items, headings and table rows.
fn blocks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.split('\n') {
        if line.trim_matches([' ', '\t']).is_empty() {
            open = false;
            continue;
        }
        match out.last_mut() {
            Some(block) if open && !NEW_BLOCK.is_match(line) => {
                block.push('\n');
                block.push_str(line);
            }
            _ => out.push(line.to_owned()),
        }
        open = true;
    }
    out
}

/// Per tier, the text after each `T<n>` up to the next tier or the end of its block.
fn segments(text: &str) -> BTreeMap<char, Vec<String>> {
    let mut found: BTreeMap<char, Vec<String>> =
        ['0', '1', '2', '3', '4'].map(|t| (t, Vec::new())).into();
    for block in blocks(&TIER_RANGE.replace_all(text, "")) {
        let marks: Vec<_> = TIER_TOKEN.captures_iter(&block).collect();
        for (index, mark) in marks.iter().enumerate() {
            let whole = mark.get_match();
            let end = marks
                .get(index + 1)
                .map_or(block.len(), |next| next.get_match().start());
            let said_none = block
                .get(..whole.start())
                .is_some_and(|before| NONE_BEFORE.is_match(before));
            let mut segment = String::from(if said_none { "none " } else { "" });
            segment.push_str(block.get(whole.end()..end).unwrap_or_default());
            if let Some(list) = mark[1].chars().next().and_then(|t| found.get_mut(&t)) {
                list.push(segment);
            }
        }
    }
    found
}

/// Every recipe and alias of a `just --dump`, submodules as `mod::name`.
pub(super) fn all_recipes<'a>(
    dump: &'a Value,
    prefix: &str,
    out: &mut BTreeMap<String, &'a Value>,
) {
    if let Some(recipes) = dump["recipes"].as_object() {
        for (name, recipe) in recipes {
            out.insert(format!("{prefix}{name}"), recipe);
        }
    }
    if let Some(aliases) = dump["aliases"].as_object() {
        for (name, alias) in aliases {
            let target = alias["target"].as_str().unwrap_or_default();
            out.insert(format!("{prefix}{name}"), &dump["recipes"][target]);
        }
    }
    if let Some(modules) = dump["modules"].as_object() {
        for (name, module) in modules {
            all_recipes(module, &format!("{prefix}{name}::"), out);
        }
    }
}

/// A recipe's lines, interpolations left out.
pub(super) fn body_lines(recipe: &Value) -> Vec<String> {
    recipe["body"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|line| {
            let parts: String = line
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            parts.trim().to_owned()
        })
        .collect()
}

/// The stages a hook runs at.
fn stages(hook: &Yaml) -> Vec<String> {
    yaml::items(yaml::get(hook, "stages"))
        .iter()
        .map(|s| yaml::text(Some(s)))
        .collect()
}

/// How many hooks run at commit time.
pub(super) fn commit_hooks(repo: &Repo<'_>) -> usize {
    let default = repo.default_stages();
    repo.hooks()
        .into_iter()
        .filter(|hook| {
            let mut set = stages(hook);
            if set.is_empty() {
                set.clone_from(&default);
            }
            set.is_empty() || set.iter().any(|s| s == "pre-commit" || s == "commit")
        })
        .count()
}

/// Everything a tier line may name.
struct Names {
    recipes: BTreeSet<String>,
    others: BTreeSet<String>,
}

impl Names {
    /// `None` when the tracked files cannot be listed.
    fn of(repo: &Repo<'_>, recipes: BTreeSet<String>) -> Option<Self> {
        let mut others: BTreeSet<String> = repo.default_stages().into_iter().collect();
        for hook in repo.hooks() {
            others.extend(stages(hook));
            others.extend(
                ["id", "alias"]
                    .into_iter()
                    .filter(|key| yaml::get(hook, key).is_some())
                    .map(|key| yaml::text(yaml::get(hook, key))),
            );
        }
        if commit_hooks(repo) > 0 {
            others.extend(["prek".to_owned(), "pre-commit".to_owned()]);
        }
        for flow in &repo.workflows {
            others.extend([
                flow.file.clone(),
                stem(&flow.file).to_owned(),
                flow.name.clone(),
                format!("{WORKFLOWS}/{}", flow.file),
            ]);
            for (id, name) in &flow.jobs {
                others.extend([id.clone(), name.clone()]);
            }
        }
        let (code, tracked) = repo.checkout.git(&["ls-files"]);
        if code != 0 {
            return None;
        }
        for path in tracked.lines() {
            others.insert(path.to_owned());
            if [".timer", ".sh", ".py"]
                .iter()
                .any(|end| path.ends_with(end))
            {
                others.insert(path.rsplit('/').next().unwrap_or(path).to_owned());
            }
        }
        Some(Self { recipes, others })
    }

    /// Whether the code span names something that is there.
    fn exists(&self, span: &str) -> bool {
        let words: Vec<&str> = span.split_whitespace().collect();
        match words.as_slice() {
            [] => false,
            ["just" | "hq", rest @ ..] => rest
                .first()
                .is_some_and(|name| self.recipes.contains(*name)),
            [first, ..] => {
                self.others.contains(span)
                    || self.others.contains(*first)
                    || self.recipes.contains(*first)
            }
        }
    }
}

fn spans(segments: &[String]) -> Vec<&str> {
    segments
        .iter()
        .flat_map(|segment| SPAN.captures_iter(segment))
        .filter_map(|found| found.get(1).map(|m| m.as_str()))
        .collect()
}

fn tier(tier: char, segments: &[String], names: &Names) -> Option<Finding> {
    let spans = spans(segments);
    if spans.iter().any(|span| names.exists(span)) {
        return None;
    }
    if matches!(tier, '1' | '3' | '4') && segments.iter().any(|s| SAYS_NONE.is_match(s)) {
        return None;
    }
    if segments.is_empty() {
        return Some(Finding::fail(
            RULE,
            format!("T{tier}: AGENTS.md has no T{tier} line"),
        ));
    }
    let quoted: Vec<String> = spans.iter().take(3).map(|s| format!("`{s}`")).collect();
    let tail = if quoted.is_empty() {
        " (its line names nothing in backticks)".to_owned()
    } else {
        format!(" (it names {})", quoted.join(", "))
    };
    Some(Finding::fail(
        RULE,
        format!("T{tier} maps to no recipe, hook or workflow that exists{tail}"),
    ))
}

/// `q-check`, the recipes the T2 line names and all their dependencies.
fn landing_recipes(recipes: &BTreeMap<String, &Value>, t2: &[String]) -> BTreeSet<String> {
    let mut wanted = vec!["q-check".to_owned()];
    for span in spans(t2) {
        let words: Vec<&str> = span.split_whitespace().collect();
        if let ["just", name, ..] = words.as_slice() {
            wanted.push((*name).to_owned());
        }
    }
    let mut seen = BTreeSet::new();
    while let Some(name) = wanted.pop() {
        let Some(recipe) = recipes.get(&name) else {
            continue;
        };
        if seen.insert(name) {
            wanted.extend(
                recipe["dependencies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|d| d["recipe"].as_str().map(str::to_owned)),
            );
        }
    }
    seen
}

/// A recipe's lines with what `just` fills in shown as `{{}}`.
pub(super) fn recipe_lines(recipe: &Value) -> Vec<String> {
    recipe["body"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|line| {
            line.as_array()
                .into_iter()
                .flatten()
                .map(|part| part.as_str().unwrap_or("{{}}"))
                .collect()
        })
        .collect()
}

/// Whether a recipe line runs no check: nothing but `true`, `:`, `exit 0`, `set`, `echo` and `printf`.
fn idle_line(line: &str) -> bool {
    let line = line.trim().trim_start_matches(['@', '-']).trim_start();
    if line.starts_with('#') {
        return true;
    }
    SEPARATOR.split(line).map(str::trim).all(|command| {
        let word = command.split_whitespace().next().unwrap_or_default();
        match word {
            "" | "true" | ":" | "set" => true,
            "exit" => command == "exit 0",
            "echo" | "printf" => !["|", ">", "$(", "`"]
                .iter()
                .any(|mark| command.contains(mark)),
            _ => false,
        }
    })
}

/// Whether the recipe and everything it depends on run no check. A dependency that is not found may run one.
fn does_nothing(recipes: &BTreeMap<String, &Value>, name: &str) -> bool {
    let mut wanted = vec![name.to_owned()];
    let mut seen = BTreeSet::new();
    while let Some(name) = wanted.pop() {
        let Some(recipe) = recipes.get(&name) else {
            return false;
        };
        if !seen.insert(name) {
            continue;
        }
        if !recipe_lines(recipe).iter().all(|line| idle_line(line)) {
            return false;
        }
        wanted.extend(
            recipe["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| d["recipe"].as_str().map(str::to_owned)),
        );
    }
    true
}

/// The gate recipes (`q-check` and what the T2 line names) that run no check.
fn idle_gates(recipes: &BTreeMap<String, &Value>, t2: &[String]) -> Vec<Finding> {
    let mut gates: BTreeSet<&str> = BTreeSet::from(["q-check"]);
    for span in spans(t2) {
        let mut words = span.split_whitespace();
        if words.next() == Some("just") {
            gates.extend(words.next());
        }
    }
    gates
        .into_iter()
        .filter(|name| does_nothing(recipes, name))
        .map(|name| {
            Finding::fail(
                RULE,
                format!(
                    "T2: `just {name}` does nothing (only true, `:`, echo), so it gates nothing"
                ),
            )
        })
        .collect()
}

/// Whether a recipe of the landing tier has a line that `wanted` accepts.
pub(super) fn landing_line(repo: &Repo<'_>, wanted: impl Fn(&str) -> bool) -> bool {
    let Some(dump) = &repo.dump else {
        return false;
    };
    let segments = segments(repo.agents.as_deref().unwrap_or_default());
    let mut recipes = BTreeMap::new();
    all_recipes(dump, "", &mut recipes);
    let landing = segments.get(&'2').map_or(&[][..], Vec::as_slice);
    landing_recipes(&recipes, landing)
        .iter()
        .filter_map(|name| recipes.get(name))
        .flat_map(|recipe| body_lines(recipe))
        .any(|line| !line.starts_with('#') && wanted(&line))
}

/// Where the landing gate runs e2e without a path selection.
fn e2e_in_landing(
    repo: &Repo<'_>,
    recipes: &BTreeMap<String, &Value>,
    t2: &[String],
) -> Option<String> {
    for name in landing_recipes(recipes, t2) {
        let runs = recipes.get(&name).is_some_and(|recipe| {
            body_lines(recipe).iter().any(|line| {
                E2E.is_match(line) && !line.starts_with('#') && !E2E_SKIPPED.is_match(line)
            })
        });
        if E2E.is_match(&name) || runs {
            return Some(format!("recipe `{name}`"));
        }
    }
    for hook in repo.hooks() {
        let selected = ["files", "types", "types_or"]
            .iter()
            .any(|key| yaml::get(hook, key).is_some())
            && !yaml::truthy(yaml::get(hook, "always_run"));
        if selected || stages(hook).iter().any(|s| s == "manual") {
            continue;
        }
        let mut command = vec![yaml::text(yaml::get(hook, "entry"))];
        command.extend(
            yaml::items(yaml::get(hook, "args"))
                .iter()
                .map(|a| yaml::text(Some(a))),
        );
        let command = command.join(" ");
        let id = yaml::text(yaml::get(hook, "id"));
        if E2E.is_match(&format!("{id} {command}")) && !E2E_SKIPPED.is_match(&command) {
            return Some(format!("hook `{id}`"));
        }
    }
    None
}

pub(super) fn check(repo: &Repo<'_>) -> Vec<Finding> {
    let Some(dump) = &repo.dump else {
        return vec![Finding::unknown(
            RULE,
            "the justfile cannot be parsed (is `just` installed?)",
        )];
    };
    let segments = segments(repo.agents.as_deref().unwrap_or_default());
    let mut recipes = BTreeMap::new();
    all_recipes(dump, "", &mut recipes);
    let Some(names) = Names::of(repo, recipes.keys().cloned().collect()) else {
        return vec![Finding::unknown(RULE, "tracked files cannot be listed")];
    };
    let mut out: Vec<Finding> = segments
        .iter()
        .filter_map(|(&t, lines)| tier(t, lines, &names))
        .collect();
    if commit_hooks(repo) == 0 {
        out.push(Finding::fail(
            RULE,
            "T0: no commit-stage hook in .pre-commit-config.yaml",
        ));
    }
    let landing = segments.get(&'2').map_or(&[][..], Vec::as_slice);
    out.extend(idle_gates(&recipes, landing));
    if let Some(at) = e2e_in_landing(repo, &recipes, landing) {
        out.push(Finding::fail(
            RULE,
            format!("heavy e2e is in the landing tier: {at} (move it to T3)"),
        ));
    }
    // a skip at landing needs a later run that blocks what the skip could have broken
    if let Some(Ok(flow)) = &repo.flow {
        out.extend(flow.zones.unbacked_enforced(&flow.periodic).iter().map(|hook| {
            Finding::fail(
                RULE,
                format!(
                    "[select] enforces a zone of {hook}, and no [periodic.<name>] that blocks release or deploy covers it"
                ),
            )
        }));
        out.extend(check_zone_file(repo, flow));
    }
    if out.is_empty() {
        out.push(Finding::new(RULE, State::Ok, ""));
    }
    out
}

/// Validate `zone-file` and every `zone:<name>` reference in `[select.zones]`.
/// When no zone uses a `zone:` reference, the zone file is not read.
fn check_zone_file(repo: &Repo<'_>, flow: &crate::flow::FlowFile) -> Vec<Finding> {
    if !flow.zones.has_zone_refs() {
        return Vec::new();
    }
    let path = flow.zones.zone_file_path();
    let text = match repo.checkout.read_strict(path) {
        None => {
            return vec![Finding::fail(
                RULE,
                format!("[select] references `zone:` entries, but zone file `{path}` is missing"),
            )];
        }
        Some(Err(error)) => {
            return vec![Finding::fail(
                RULE,
                format!("[select] zone file `{path}` cannot be read: {error}"),
            )];
        }
        Some(Ok(text)) => text,
    };
    let zf = match crate::flow::ZoneFile::parse(&text) {
        Ok(zf) => zf,
        Err(error) => {
            return vec![Finding::fail(
                RULE,
                format!("[select] zone file `{path}` is invalid: {error}"),
            )];
        }
    };
    let mut findings = Vec::new();
    for (zone_name, zone) in &flow.zones.zones {
        if !zone.has_zone_refs() {
            continue;
        }
        for entry in zone.needs.iter().chain(&zone.safe) {
            if let Some(name) = crate::flow::zone_ref(entry)
                && zf.get(name).is_none()
            {
                findings.push(Finding::fail(
                    RULE,
                    format!(
                        "[select.zones.{zone_name}] references unknown zone `zone:{name}` (not in `{path}`)"
                    ),
                ));
            }
        }
        for def in &zf.zones {
            let listed = zone
                .needs
                .iter()
                .chain(&zone.safe)
                .any(|entry| crate::flow::zone_ref(entry) == Some(def.name.as_str()));
            if !listed {
                findings.push(Finding::fail(
                    RULE,
                    format!(
                        "[select.zones.{zone_name}] leaves zone `{}` unlisted in needs or safe",
                        def.name
                    ),
                ));
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_of_tiers_maps_no_tier() {
        let found = segments("kind: library; tiers T0 to T4, release by tag");
        assert!(found.values().all(Vec::is_empty), "{found:?}");
    }

    #[test]
    fn a_segment_ends_at_the_next_tier_or_block() {
        let found = segments("- T0 commit: `a`. T1 push: `b`.\n- T2: `c`\n\nprose `d`");
        assert_eq!(found[&'0'], [" commit: `a`. "]);
        assert_eq!(found[&'1'], [" push: `b`."]);
        assert_eq!(found[&'2'], [": `c`"]);
    }

    #[test]
    fn no_before_a_tier_says_none() {
        let found = segments("There is no T3 (a note) and no scheduled T4 yet.");
        assert!(SAYS_NONE.is_match(&found[&'3'][0]));
        assert!(SAYS_NONE.is_match(&found[&'4'][0]));
    }
}
