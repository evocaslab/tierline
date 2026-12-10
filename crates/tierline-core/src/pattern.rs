//! Compile a constant regular expression once.

use std::sync::LazyLock;

use regex::Regex;

/// A lazily compiled constant pattern.
pub(crate) type Pattern = LazyLock<Regex>;

/// Compile a pattern written in the source.
#[expect(
    clippy::expect_used,
    reason = "a constant pattern: every one is exercised by the tests"
)]
pub(crate) fn compile(source: &str) -> Regex {
    Regex::new(source).expect("a constant pattern compiles")
}
