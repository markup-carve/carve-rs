//! What the profile of an export asks of a node type.

pub(super) fn is_block_type(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "heading"
            | "list"
            | "list_item"
            | "block_quote"
            | "div"
            | "admonition"
            | "directive"
            | "code_block"
            | "raw_block"
            | "table"
            | "line_block"
            | "definition_list"
            | "figure_group"
            | "include"
            | "block_extension"
            | "thematic_break"
    )
}

pub(super) fn is_structural(kind: &str) -> bool {
    matches!(
        kind,
        "document" | "section" | "table_group" | "table_row" | "table_cell"
    )
}

pub(super) fn is_container_kind(kind: &str) -> bool {
    matches!(kind, "list" | "block_quote" | "div" | "admonition")
}

pub(super) fn is_unwritten(kind: &str) -> bool {
    matches!(
        kind,
        "comment"
            | "frontmatter"
            | "link_reference_definition"
            | "abbreviation_def"
            | "snippet_definition"
            | "citation_definition"
            | "footnote"
    )
}

/// Whether the exports write the `fallback` nodes of an extension and not its children.
pub(super) fn writes_fallback(kind: &str, name: Option<&str>, fallback: Option<usize>) -> bool {
    match kind {
        "block_extension" => fallback.is_some_and(|nodes| nodes > 0),
        "inline_extension" => fallback.is_some() && name.is_some_and(|name| name.contains('.')),
        _ => false,
    }
}
