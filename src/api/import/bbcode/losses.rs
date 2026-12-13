//! Losses whose existence depends on the final BBCode tag ancestry.

use super::{Item, is_block, loss};
use crate::api::{ByteRange, Entry};

/// A mismatched closer can move a closed block across an inline host.
pub(super) fn flattened_blocks(items: &[Item]) -> Vec<Entry> {
    let mut pending: Vec<_> = items.iter().rev().map(|item| (item, None, false)).collect();
    let mut losses = Vec::new();
    while let Some((item, parent, flattened)) = pending.pop() {
        let Item::Tag(tag) = item else { continue };
        let mapped = is_block(&tag.name) && parent.is_some_and(flattens_block) && !flattened;
        if mapped {
            let mut entry = loss(
                "import-element-mapped",
                &tag.name,
                "BBCode block tag inside an inline tag is flattened; its text is kept",
            );
            entry.range = Some(ByteRange::new(tag.start, tag.start + tag.open_len));
            losses.push(entry);
        }
        pending.extend(
            tag.children
                .iter()
                .rev()
                .map(|child| (child, Some(tag.name.as_str()), flattened || mapped)),
        );
    }
    losses
}

fn flattens_block(parent: &str) -> bool {
    !is_block(parent) && !matches!(parent, "*" | "td" | "th")
}
