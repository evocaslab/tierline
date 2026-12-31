//! A hook config or workflow with its versions and SHA pins blanked: two texts that then match differ in pins only,
//! as an update bot or a release writes them. Line by line, so every other byte, comments included, still counts. For
//! a SHA-pinned action with a single-word non-version comment (e.g. `# main`), only the SHA is blanked and the
//! comment word stays, so a branch change still counts. A layout it does not know (a flow mapping, a branch as a ref)
//! is left as it is, which keeps it a change.

use crate::pattern::{Pattern, compile};

/// `uses: owner/repo@<sha or version> # <version>`
static USES: Pattern = Pattern::new(|| {
    compile(
        r#"^([ \t]*(?:- )?uses:[ \t]*["']?[^@\s"'#]+)@(?:[0-9a-f]{40}|v?\d+(?:\.\d+)*)(["']?)(?:[ \t]+#[ \t]*(?:tag=)?v?\d[\w.+-]*)?[ \t]*$"#,
    )
});

/// `uses: owner/repo@<sha> # <branch>`
static USES_BRANCH: Pattern = Pattern::new(|| {
    compile(
        r#"^([ \t]*(?:- )?uses:[ \t]*["']?[^@\s"'#]+)@[0-9a-f]{40}(["']?)[ \t]+#[ \t]*([^\s"'#]+)[ \t]*$"#,
    )
});

/// `rev: <sha or version> # frozen: <version>`
static REV: Pattern = Pattern::new(|| {
    compile(
        r#"^([ \t]*(?:- )?rev:[ \t]*)["']?(?:[0-9a-f]{40}|v?\d+(?:\.\d+)*(?:[-+.]?[0-9A-Za-z]+)*)["']?(?:[ \t]+#[ \t]*(?:frozen:[ \t]*)?v?\d[\w.+-]*)?[ \t]*$"#,
    )
});

static DEPENDENCIES: Pattern =
    Pattern::new(|| compile(r"^([ \t]*)(?:- )?additional_dependencies:(.*)$"));

/// The version of one dependency: after a comparison, `@` or `:`, up to the end of the item.
static VERSION: Pattern = Pattern::new(|| {
    compile(
        r#"(==|~=|>=|<=|<|>|@|:)(?:[0-9a-f]{40}|v?\d+(?:\.\d+)*(?:[-+.]?[0-9A-Za-z]+)*)(["',\] \t]|$)"#,
    )
});

/// `run:` with its indent and dash, and what follows it.
static RUN: Pattern = Pattern::new(|| compile(r"^([ \t]*(?:- )?)run:(.*)$"));

/// `name==X.Y`, a word of its own or the value of an option: a shell comparison has spaces or a `$`.
static PACKAGE: Pattern = Pattern::new(|| {
    compile(
        r#"(^|[ \t"'=])([A-Za-z0-9][\w.-]*(?:\[[\w.,-]*\])?==)v?\d+(?:\.\d+)+(?:[-+.]?[0-9A-Za-z]+)*"#,
    )
});

/// A cache or artifact retention option: it tunes a run, not the flow.
static OPTION: Pattern = Pattern::new(|| {
    compile(
        r"^[ \t]*(?:enable-cache:[ \t]*(?:true|false)|cache-dependency-glob:.*|retention-days:[ \t]*\d+)[ \t]*(?:#.*)?$",
    )
});

/// The first line of a pinned `Swatinem/rust-cache` step.
static RUST_CACHE: Pattern = Pattern::new(|| {
    compile(
        r#"^[ \t]*- uses:[ \t]*["']?Swatinem/rust-cache@(?:[0-9a-f]{40}|v?\d+(?:\.\d+)*)["']?(?:[ \t]+#.*)?[ \t]*$"#,
    )
});

/// Blank `name==version` package pins in a `run:` script.
pub(super) fn blank_run(text: &str) -> String {
    text.split('\n')
        .map(|line| PACKAGE.replace_all(line, "${1}${2}PIN").into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A `with:` key, while it is not known whether any of its lines stays.
struct With {
    at: usize,
    indent: usize,
    dropped: bool,
}

/// Remove a `with:` whose every line was an exempt option.
fn close(with: Option<With>, out: &mut Vec<String>) {
    if let Some(with) = with.filter(|with| with.dropped) {
        out.remove(with.at);
    }
}

/// A workflow without the pins of its actions, the `name==version` of its `run:` commands, its cache and retention
/// options and its pinned `rust-cache` steps.
pub(super) fn workflow(text: &str) -> String {
    // The column of the `run` key while its block or continued value goes on.
    let mut run = None;
    // The column of a dropped step while its lines go on, and the blank lines seen in it.
    let mut step = None;
    let mut blanks = Vec::new();
    let mut with: Option<With> = None;
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let blank = line.trim().is_empty();
        let indent = line.len() - line.trim_start().len();
        if let Some(key) = step {
            if blank {
                blanks.push(line.to_owned());
                continue;
            }
            if indent > key {
                blanks.clear();
                continue;
            }
            step = None;
            keep_blanks(&mut blanks, &mut out);
        }
        let inside = run.is_some_and(|key| blank || indent > key);
        if !inside {
            run = RUN.captures(line).map(|found| found[1].len());
        }
        if run.is_none() && RUST_CACHE.is_match(line) {
            close(with.take(), &mut out);
            step = Some(indent);
            continue;
        }
        if let Some(open) = with.as_mut().filter(|open| !blank && indent > open.indent) {
            if run.is_none() && OPTION.is_match(line) {
                open.dropped = true;
                continue;
            }
            with = None;
        } else if !blank {
            close(with.take(), &mut out);
            if line.trim() == "with:" && !inside {
                with = Some(With {
                    at: out.len(),
                    indent,
                    dropped: false,
                });
            }
        }
        if run.is_some() {
            out.push(PACKAGE.replace_all(line, "${1}${2}PIN").into_owned());
        } else if !OPTION.is_match(line) {
            out.push(action(line));
        }
    }
    keep_blanks(&mut blanks, &mut out);
    close(with, &mut out);
    out.join("\n")
}

fn action(line: &str) -> String {
    if USES.is_match(line) {
        USES.replace(line, "${1}@PIN${2}").into_owned()
    } else {
        USES_BRANCH
            .replace(line, "${1}@PIN${2} # ${3}")
            .into_owned()
    }
}

/// The blank lines after a dropped step stay only when none stands before it.
fn keep_blanks(blanks: &mut Vec<String>, out: &mut Vec<String>) {
    if out.last().is_some_and(|line| line.trim().is_empty()) {
        blanks.clear();
    } else {
        out.append(blanks);
    }
}

fn dependency(line: &str) -> String {
    VERSION.replace_all(line, "${1}PIN${2}").into_owned()
}

/// Where the lines of an `additional_dependencies` list are.
enum List {
    Outside,
    /// `[ … ]` that is not closed yet.
    Inline,
    /// `- item` lines at this indent or deeper.
    Block(usize),
}

/// A hook config without its `rev`s and the versions of `additional_dependencies`.
pub(super) fn config(text: &str) -> String {
    let mut list = List::Outside;
    let mut out = Vec::new();
    for line in text.split('\n') {
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start().len();
        let inside = match list {
            List::Outside => false,
            List::Inline => true,
            List::Block(key) => {
                trimmed.is_empty()
                    || trimmed.starts_with('#')
                    || (trimmed.starts_with("- ") && indent >= key)
            }
        };
        if inside {
            if matches!(list, List::Inline) && trimmed.ends_with(']') {
                list = List::Outside;
            }
            out.push(dependency(line));
        } else if let Some(found) = DEPENDENCIES.captures(line) {
            let rest = found.get(2).map_or("", |m| m.as_str());
            let value = rest.trim();
            list = if value.is_empty() {
                List::Block(found[1].len())
            } else if value.starts_with('[') && !value.ends_with(']') {
                List::Inline
            } else {
                List::Outside
            };
            let key = line.strip_suffix(rest).unwrap_or_default();
            out.push(format!("{key}{}", dependency(rest)));
        } else {
            list = List::Outside;
            out.push(REV.replace(line, "${1}PIN").into_owned());
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";
    const OTHER_SHA: &str = "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2";

    #[test]
    fn action_pins_are_blanked() {
        let pinned = format!("      - uses: a/b/c@{SHA} # v7.0.1");
        assert_eq!(workflow(&pinned), "      - uses: a/b/c@PIN");
        assert_eq!(workflow("uses: 'a/b@v4'"), "uses: 'a/b@PIN'");
        for kept in [
            "uses: a/b@main",
            "uses: ./local",
            "uses: a/b@v4 # keep: needed for x",
        ] {
            assert_eq!(workflow(kept), kept);
        }
    }

    #[test]
    fn branch_comment_sha_pins_keep_the_branch_word() {
        for branch in ["main", "stable", "release/v1"] {
            let old = format!("steps:\n  - uses: owner/x@{SHA} # {branch}\n");
            let new = format!("steps:\n  - uses: owner/x@{OTHER_SHA} # {branch}\n");
            let expected = format!("steps:\n  - uses: owner/x@PIN # {branch}\n");
            assert_eq!(workflow(&old), expected);
            assert_eq!(workflow(&old), workflow(&new));
        }
        let quoted = format!("uses: 'owner/x@{SHA}' # main");
        assert_eq!(workflow(&quoted), "uses: 'owner/x@PIN' # main");
        let main = format!("uses: owner/x@{SHA} # main");
        let stable = format!("uses: owner/x@{SHA} # stable");
        assert_ne!(workflow(&main), workflow(&stable));
        for kept in [
            format!("uses: owner/x@{SHA} # keep: needed for x"),
            format!("uses: owner/x@{SHA} # main branch"),
            format!("uses: 'owner/x@{SHA} # main'"),
            "uses: owner/x@v4 # main".to_owned(),
            "uses: a/b@main".to_owned(),
        ] {
            assert_eq!(workflow(&kept), kept);
        }
    }

    const PLAIN: &str =
        "steps:\n  - uses: a/setup@v1\n\n  - uses: a/upload@v1\n    with:\n      path: out\n";

    #[test]
    fn cache_and_retention_tuning_is_no_change() {
        let cache = format!("  - uses: Swatinem/rust-cache@{SHA} # v2.8.0\n");
        let tuned = [
            PLAIN.replace("path: out\n", "path: out\n      retention-days: 14 # short\n"),
            PLAIN.replace(
                "a/setup@v1\n",
                "a/setup@v1\n    with:\n      enable-cache: true\n      cache-dependency-glob: \"**/uv.lock\"\n",
            ),
            PLAIN.replace("a/setup@v1\n", &format!("a/setup@v1\n{cache}")),
            PLAIN.replace(
                "  - uses: a/upload",
                &format!("{cache}    with:\n\n      shared-key: x\n\n  - uses: a/upload"),
            ),
            format!("{PLAIN}{cache}    with:\n      shared-key: x\n"),
        ];
        for text in tuned {
            assert_eq!(workflow(&text), workflow(PLAIN), "{text}");
        }
    }

    #[test]
    fn other_edits_near_tuning_stay_changes() {
        for added in [
            "  - uses: Swatinem/rust-cache@main\n",
            "  - run: make\n",
            "  - run: |\n      retention-days: 1\n",
            "    with:\n      name: x\n",
            "    with:\n",
            "      retention-days: ${{ inputs.days }}\n",
        ] {
            assert_ne!(
                workflow(&format!("{PLAIN}{added}")),
                workflow(PLAIN),
                "{added}"
            );
        }
    }

    #[test]
    fn package_pins_in_run_commands_are_blanked() {
        for (line, blanked) in [
            (
                "      - run: pipx run --spec a-b==0.3.1 a-b check .",
                "      - run: pipx run --spec a-b==PIN a-b check .",
            ),
            (
                "run: uvx --from=a[x,y]==1.2.3rc1 a && pip install 'b==v2.0'",
                "run: uvx --from=a[x,y]==PIN a && pip install 'b==PIN'",
            ),
            (
                "  run: |\n    echo\n\n    pip install a==1.0\n  name: a==1.0",
                "  run: |\n    echo\n\n    pip install a==PIN\n  name: a==1.0",
            ),
        ] {
            assert_eq!(workflow(line), blanked);
        }
        for kept in [
            "name: a==1.0",
            "run: test \"$a\" == 1.0",
            "run: test $a==1.0",
            "run: python -c 'assert x==1'",
            "run: pip install a>=1.0",
        ] {
            assert_eq!(workflow(kept), kept);
        }
    }

    #[test]
    fn hook_revisions_are_blanked() {
        for rev in [
            "v6.0.0".to_owned(),
            "\"v0.2.2\"".to_owned(),
            "v0.11.0.1-1".to_owned(),
            format!("{SHA}  # frozen: v1.2.3"),
        ] {
            assert_eq!(config(&format!("  rev: {rev}")), "  rev: PIN");
        }
        assert_eq!(config("  rev: main"), "  rev: main");
    }

    #[test]
    fn versions_are_blanked_in_dependency_lists_only() {
        assert_eq!(
            config(
                "  additional_dependencies: [\"a==1.0\", 'b[x]>=2,<3', c@1.2.3]\n  args: [x==1]"
            ),
            "  additional_dependencies: [\"a==PIN\", 'b[x]>=PIN,<PIN', c@PIN]\n  args: [x==1]"
        );
        assert_eq!(
            config("  additional_dependencies:\n  # why\n  - cli:rg:14.1.0\n  args:\n  - x==1"),
            "  additional_dependencies:\n  # why\n  - cli:rg:PIN\n  args:\n  - x==1"
        );
        assert_eq!(
            config("  additional_dependencies: [\n    a==1.0,\n  ]\n  entry: x==1"),
            "  additional_dependencies: [\n    a==PIN,\n  ]\n  entry: x==1"
        );
    }
}
