//! Losses whose existence depends on the final BBCode tag ancestry.

use super::{Item, is_block, loss};
use crate::api::{ByteRange, Entry};

/// A mismatched closer can move a closed block across an inline host.
pub(super) fn flattened_blocks(items: &[Item]) -> Vec<Entry> {
    let mut pending: Vec<_> = items
        .iter()
        .rev()
        .map(|item| (item, false, false))
        .collect();
    let mut losses = Vec::new();
    while let Some((item, inline, flattened)) = pending.pop() {
        let Item::Tag(tag) = item else { continue };
        let mapped = inline && is_block(&tag.name) && !flattened;
        if mapped {
            let mut entry = loss(
                "import-element-mapped",
                &tag.name,
                "BBCode block tag inside an inline tag is flattened; its text is kept",
            );
            entry.range = Some(ByteRange::new(tag.start, tag.start + tag.open_len));
            losses.push(entry);
        }
        let child_inline = inline || is_inline_host(&tag.name);
        pending.extend(
            tag.children
                .iter()
                .rev()
                .map(|child| (child, child_inline, flattened || mapped)),
        );
    }
    losses
}

fn is_inline_host(name: &str) -> bool {
    matches!(
        name,
        "b" | "i"
            | "u"
            | "s"
            | "strike"
            | "sup"
            | "sub"
            | "color"
            | "size"
            | "font"
            | "url"
            | "email"
    )
}
