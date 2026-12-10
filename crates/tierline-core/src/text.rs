//! Text that came from the repo or a log, made safe to print.

/// The text with every control character written out (`\n`, `\u{1b}`): it cannot add a line or move the cursor.
#[must_use]
pub fn printable(text: &str) -> String {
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
