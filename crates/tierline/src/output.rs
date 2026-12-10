//! The only places that write to the terminal. A closed pipe is not an error.

use std::io::Write as _;

/// One line on standard output.
pub(crate) fn line(text: &str) {
    let _closed = writeln!(std::io::stdout(), "{text}").is_err();
}

/// One line on standard error.
pub(crate) fn error(text: &str) {
    let _closed = writeln!(std::io::stderr(), "{text}").is_err();
}
