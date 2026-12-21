//! A hook config or workflow with its versions and SHA pins blanked: two texts that then match differ in pins only,
//! as an update bot or a release writes them. Line by line, so every other byte, comments included, still counts. A
//! layout it does not know (a flow mapping, a branch as a ref) is left as it is, which keeps it a change.

use crate::pattern::{Pattern, compile};

/// `uses: owner/repo@<sha or version> # <version>`
static USES: Pattern = Pattern::new(|| {
    compile(
        r#"^([ \t]*(?:- )?uses:[ \t]*["']?[^@\s"'#]+)@(?:[0-9a-f]{40}|v?\d+(?:\.\d+)*)(["']?)(?:[ \t]+#[ \t]*(?:tag=)?v?\d[\w.+-]*)?[ \t]*$"#,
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

/// A cache or retention option whose value an update may change: `retention-days`, `enable-cache`,
/// `cache-dependency-glob`.
static OPTION: Pattern =
    Pattern::new(|| compile(r"^([ \t]*(?:retention-days|enable-cache|cache-dependency-glob):).*$"));

/// A pinned `Swatinem/rust-cache` step line: the cache is not part of what a pin change decides.
static RUST_CACHE: Pattern = Pattern::new(|| {
    compile(r#"^[ \t]*(?:- )?uses:[ \t]*["']?Swatinem/rust-cache@[^\s"'#]+["']?(?:[ \t]+#.*)?$"#)
});

/// Blank `name==version` package pins in a `run:` script.
pub(super) fn blank_run(text: &str) -> String {
    text.split('\n')
        .map(|line| PACKAGE.replace_all(line, "${1}${2}PIN").into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A workflow without the pins of its actions and the `name==version` of its `run:` commands.
pub(super) fn workflow(text: &str) -> String {
    // The column of the `run` key while its block or continued value goes on.
    let mut run = None;
    let mut out = Vec::new();
    for line in text.split('\n') {
        let indent = line.len() - line.trim_start().len();
        let inside = run.is_some_and(|key| line.trim().is_empty() || indent > key);
        if !inside {
            run = RUN.captures(line).map(|found| found[1].len());
        }
        if run.is_none() && RUST_CACHE.is_match(line) {
            continue;
        }
        out.push(if run.is_some() {
            PACKAGE.replace_all(line, "${1}${2}PIN").into_owned()
        } else if OPTION.is_match(line) {
            OPTION.replace(line, "${1} PIN").into_owned()
        } else {
            USES.replace(line, "${1}@PIN${2}").into_owned()
        });
    }
    out.join("\n")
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
    fn cache_and_retention_options_are_exempt() {
        assert_eq!(
            workflow("        retention-days: 14"),
            "        retention-days: PIN"
        );
        assert_eq!(workflow("  enable-cache: true"), "  enable-cache: PIN");
        assert_eq!(
            workflow("  cache-dependency-glob: \"**/uv.lock\""),
            "  cache-dependency-glob: PIN"
        );
        assert_eq!(
            workflow(&format!(
                "a\n      - uses: Swatinem/rust-cache@{SHA} # v2.8.0\nb"
            )),
            "a\nb"
        );
        // Only outside a `run:` script, and only that action.
        assert_eq!(
            workflow("run: |\n  retention-days: 1"),
            "run: |\n  retention-days: 1"
        );
        assert_eq!(
            workflow("  name: retention-days: 1"),
            "  name: retention-days: 1"
        );
        assert_eq!(
            workflow("uses: Swatinem/other@main"),
            "uses: Swatinem/other@main"
        );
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
