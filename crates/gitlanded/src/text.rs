//! Text that came from the repository or from `git`, made safe to print, and the two ways to the terminal.

use std::io::Write as _;

/// The text with every control character written out (`\n`, `\u{1b}`): it cannot add a line or move the cursor.
pub(crate) fn printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// One line on standard output. A closed pipe is not an error.
pub(crate) fn line(text: &str) {
    let _closed = writeln!(std::io::stdout(), "{text}").is_err();
}

/// One line on standard error.
pub(crate) fn error(text: &str) {
    let _closed = writeln!(std::io::stderr(), "{text}").is_err();
}
