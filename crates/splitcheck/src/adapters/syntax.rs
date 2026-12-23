//! What the tree-sitter adapters share.

use tree_sitter::{Language, Node, Parser};

/// Parse `text` and give every node to `visit`, which says whether to look inside it. A broken file is still read:
/// the grammars recover from errors.
pub(super) fn walk(text: &str, grammar: &Language, mut visit: impl FnMut(Node<'_>) -> bool) {
    let mut parser = Parser::new();
    // The grammars are built for this version of the library, so neither step fails.
    if parser.set_language(grammar).is_err() {
        return;
    }
    let Some(tree) = parser.parse(text, None) else {
        return;
    };
    let mut next = vec![tree.root_node()];
    while let Some(node) = next.pop() {
        if visit(node) {
            let mut cursor = node.walk();
            next.extend(node.named_children(&mut cursor));
        }
    }
}

/// The source text of a node.
pub(super) fn source<'a>(node: Node<'_>, text: &'a str) -> &'a str {
    text.get(node.byte_range()).unwrap_or("")
}
