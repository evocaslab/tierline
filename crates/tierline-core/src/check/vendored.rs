//! `no-vendored`: no copy of a script that this tool replaces.

use super::Finding;
use super::repo::Repo;

const RULE: &str = "no-vendored";
/// Each path of a replaced script, and what to run instead.
const PATHS: [(&str, &str); 6] = [
    ("scripts/needs.py", "run this tool"),
    ("scripts/dev_flow_check.py", "run this tool"),
    ("scripts/no_backlog_files.py", "run this tool"),
    ("scripts/quality/landed-check.sh", "run `tierline landed`"),
    ("scripts/git/cleanup-branches.sh", "run `tierline branches`"),
    (
        "scripts/setup/setup-just.sh",
        "run `uv tool install rust-just`",
    ),
];
/// The text a vendored copy carries, matched in any case. Split so that this file does not carry it.
const MARKER: &str = concat!("vendored by ", "HQ");
/// A copy says so in a comment this near its top.
const HEADER_LINES: usize = 10;
const PROSE: [&str; 5] = ["md", "mdx", "rst", "txt", "adoc"];
const COMMENTS: [&str; 7] = ["#", "//", "/*", "*", "--", ";", "<!--"];

/// Whether a script or config says in its header comment that it is a copy; a mention elsewhere does not count.
fn marked(repo: &Repo<'_>, path: &str) -> bool {
    let prose = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PROSE.iter().any(|p| e.eq_ignore_ascii_case(p)));
    let marker = MARKER.to_ascii_lowercase();
    !prose
        && repo.checkout.read(path).is_some_and(|text| {
            text.lines().take(HEADER_LINES).any(|line| {
                let line = line.trim_start();
                COMMENTS.iter().any(|start| line.starts_with(start))
                    && line.to_ascii_lowercase().contains(&marker)
            })
        })
}

pub(super) fn check(repo: &Repo<'_>) -> Vec<Finding> {
    // exit 1: nothing found
    let (code, out) = repo
        .checkout
        .git(&["grep", "-I", "-i", "-l", "-z", "-F", "-e", MARKER]);
    let mut out_lines: Vec<Finding> = PATHS
        .into_iter()
        .filter(|(path, _)| repo.checkout.is_file(path))
        .map(|(path, instead)| {
            Finding::fail(
                RULE,
                format!("{path} is a vendored copy: remove it and {instead} instead"),
            )
        })
        .collect();
    if code == 0 {
        out_lines.extend(
            out.split('\0')
                .filter(|path| {
                    !path.is_empty()
                        && !PATHS.iter().any(|(known, _)| known == path)
                        && marked(repo, path)
                })
                .map(|path| Finding::fail(RULE, format!("{path} carries the \"{MARKER}\" marker"))),
        );
    } else if code != 1 && out_lines.is_empty() {
        return vec![Finding::unknown(RULE, "tracked files cannot be searched")];
    }
    if out_lines.is_empty() {
        out_lines.push(Finding::ok(RULE, ""));
    }
    out_lines
}
