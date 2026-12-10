//! `backlog-files`: item files of a repo whose backlog lives elsewhere.

use crate::pattern::{Pattern, compile};

static ITEM_FILE: Pattern = Pattern::new(|| compile(r"(?:^|/)docs/backlog/B-[^/]*\.md$"));

/// The paths that are backlog item files (`docs/backlog/B-*.md`), in the given order, without repeats.
#[must_use]
pub fn item_files<S: AsRef<str>>(paths: &[S]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for path in paths {
        let path = path.as_ref();
        if ITEM_FILE.is_match(&path.replace('\\', "/")) && !found.iter().any(|seen| seen == path) {
            found.push(path.to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_item_files_are_listed_once() {
        let paths = [
            "docs/backlog/B-1-a.md",
            "sub/docs/backlog/B-2-b.md",
            "docs/backlog/README.md",
            "docs/backlog/B-3.txt",
            "B-3.md",
            "docs\\backlog\\B-4.md",
            "docs/backlog/B-1-a.md",
        ];
        assert_eq!(
            item_files(&paths),
            [
                "docs/backlog/B-1-a.md",
                "sub/docs/backlog/B-2-b.md",
                "docs\\backlog\\B-4.md"
            ]
        );
    }
}
