//! `types`, `types_or` and `exclude_types` from a file's extension, the little of `identify` that needs no content.

use super::Change;

/// (extension, its tags besides `file` and `text`).
const TABLE: [(&str, &[&str]); 27] = [
    ("bash", &["shell", "bash"]),
    ("cjs", &["javascript"]),
    ("css", &["css"]),
    ("go", &["go"]),
    ("html", &["html"]),
    ("ipynb", &["jupyter"]),
    ("js", &["javascript"]),
    ("json", &["json"]),
    ("jsx", &["jsx"]),
    ("md", &["markdown"]),
    ("mjs", &["javascript"]),
    ("py", &["python"]),
    ("pyi", &["pyi"]),
    ("rs", &["rust"]),
    ("scss", &["scss"]),
    ("sh", &["shell", "sh"]),
    ("sql", &["sql"]),
    ("svg", &["svg", "image", "xml"]),
    ("toml", &["toml"]),
    ("ts", &["ts"]),
    ("tsx", &["tsx"]),
    ("txt", &["plain-text"]),
    ("vue", &["vue"]),
    ("xml", &["xml"]),
    ("yaml", &["yaml"]),
    ("yml", &["yaml"]),
    ("zsh", &["shell", "zsh"]),
];

/// Whether the file has the tag, `None` when its name does not say.
fn has(change: &Change, tag: &str) -> Option<bool> {
    if change.symlink {
        return None;
    }
    if tag == "file" {
        return Some(true);
    }
    let name = change.path.rsplit('/').next().unwrap_or_default();
    // `identify` knows this one by its whole name
    if name == "CMakeLists.txt" {
        return None;
    }
    let (_, extension) = name.rsplit_once('.')?;
    let (_, tags) = TABLE.iter().find(|(known, _)| *known == extension)?;
    match tag {
        "text" => Some(true),
        "binary" => Some(false),
        _ if tags.contains(&tag) => Some(true),
        _ => TABLE
            .iter()
            .any(|(_, other)| other.contains(&tag))
            .then_some(false),
    }
}

/// Whether the file passes all of `types`, one of `types_or` (when given) and none of `exclude_types`.
pub(super) fn decide(
    change: &Change,
    types: &[String],
    types_or: &[String],
    exclude_types: &[String],
) -> Option<bool> {
    let each = |tags: &[String]| -> Vec<Option<bool>> {
        tags.iter().map(|tag| has(change, tag)).collect()
    };
    let (all, any, none) = (each(types), each(types_or), each(exclude_types));
    let any_fails = !any.is_empty() && any.iter().all(|found| *found == Some(false));
    if all.contains(&Some(false)) || any_fails || none.contains(&Some(true)) {
        return Some(false);
    }
    let sure = all.iter().all(|found| *found == Some(true))
        && (any.is_empty() || any.contains(&Some(true)))
        && none.iter().all(|found| *found == Some(false));
    sure.then_some(true)
}
