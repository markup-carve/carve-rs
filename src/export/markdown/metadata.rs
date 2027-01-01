//! C2-T-086: the metadata blocks of a Markdown file. The leading frontmatter of the document is written, and each other
//! block is reported.

use super::super::common::written_blocks;
use super::blocks::block_abbreviation_def;
use super::blocks_more::note_children;
use super::{Exporter, HashSet, NodeId, R, State, children, footnote_definitions, sv, ty};
use serde_json::Value;

/// The frontmatter of the file, from the first child of the document (C2-A-049).
pub(super) fn frontmatter(x: &Exporter<'_>) -> String {
    let first = children(x.document).first();
    let Some(node) = first.filter(|node| ty(node) == "frontmatter") else {
        return String::new();
    };
    let value = sv(node, "value").unwrap_or("");
    let value = value.strip_suffix('\n').unwrap_or(value);
    let format = sv(node, "format").unwrap_or("");
    format!(
        "---{}\n{value}\n---\n\n",
        if format == "yaml" { "" } else { format }
    )
}

/// The block handler: the leading frontmatter is written in front of the body, every other block is lost.
pub(super) fn block_frontmatter<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let first = children(m.x.document).first();
    if first.is_none_or(|first| NodeId::of(first) != NodeId::of(node)) {
        let message = "Dropped a metadata block that is not the leading frontmatter in Markdown";
        m.x.loss(node, "markdown-metadata-dropped", message);
    }
    Ok(String::new())
}

/// Reports the metadata blocks and the abbreviation definitions (C2-T-084) in the note definitions that are not
/// written, such as a repeated one.
pub(super) fn unwritten_note_definitions(m: &mut State<'_, '_>) -> Result<(), crate::api::Error> {
    let written: HashSet<NodeId<'_>> = footnote_definitions(m.x)
        .into_iter()
        .map(NodeId::of)
        .collect();
    let mut pending = vec![(m.x.document, false)];
    while let Some((node, is_lost)) = pending.pop() {
        // A snippet can refer to a note inside one that is not written, so each note decides for itself.
        let is_lost = match ty(node) {
            "footnote" => !written.contains(&NodeId::of(node)),
            "frontmatter" if is_lost => {
                block_frontmatter(m, node)?;
                continue;
            }
            "abbreviation_def" if is_lost => {
                block_abbreviation_def(m, node)?;
                continue;
            }
            "snippet_definition" => continue,
            "block_extension" => {
                let lists = written_blocks(m.x, node).into_iter().rev();
                pending.extend(lists.flat_map(|list| list.iter().rev().map(|n| (n, is_lost))));
                continue;
            }
            _ => is_lost,
        };
        let mut inner = Vec::new();
        for (key, value) in node.as_object().into_iter().flatten() {
            if key != "pos" && key != "attrs" {
                note_children(value, &mut inner);
            }
        }
        pending.extend(inner.into_iter().rev().map(|node| (node, is_lost)));
    }
    Ok(())
}
