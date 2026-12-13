//! Losses whose existence depends on the final `BBCode` tag ancestry.

use super::{Item, Tag, is_block, loss};
use crate::api::{ByteRange, Entry};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParentRole {
    Root,
    Block,
    Cell,
    ListItem,
    TableRow,
    FlatteningHost,
}

enum Pending<'a> {
    Visit(&'a Item, ParentRole, bool),
    RowLoss(&'a Tag),
}

/// A mismatched closer can move a closed block across a flattening host.
pub(super) fn flattened_blocks(items: &[Item]) -> Vec<Entry> {
    let mut pending: Vec<_> = items
        .iter()
        .rev()
        .map(|item| Pending::Visit(item, ParentRole::Root, false))
        .collect();
    let mut losses = Vec::new();
    while let Some(next) = pending.pop() {
        let (item, parent, flattened) = match next {
            Pending::Visit(item, parent, flattened) => (item, parent, flattened),
            Pending::RowLoss(tag) => {
                losses.push(mapped_loss(tag));
                continue;
            }
        };
        let Item::Tag(tag) = item else { continue };
        let mapped = is_block(&tag.name)
            && matches!(parent, ParentRole::FlatteningHost | ParentRole::TableRow)
            && !flattened;
        if mapped {
            if parent == ParentRole::TableRow {
                pending.push(Pending::RowLoss(tag));
            } else {
                losses.push(mapped_loss(tag));
            }
        }
        let child_role = parent_role(&tag.name);
        let child_flattened = flattened || (mapped && parent == ParentRole::FlatteningHost);
        pending.extend(
            tag.children
                .iter()
                .rev()
                .map(|child| Pending::Visit(child, child_role, child_flattened)),
        );
    }
    losses
}

fn mapped_loss(tag: &Tag) -> Entry {
    let mut entry = loss(
        "import-element-mapped",
        &tag.name,
        "BBCode block tag inside an inline tag is flattened; its text is kept",
    );
    entry.range = Some(ByteRange::new(tag.start, tag.start + tag.open_len));
    entry
}

fn parent_role(name: &str) -> ParentRole {
    if is_block(name) {
        return ParentRole::Block;
    }
    match name {
        "*" => ParentRole::ListItem,
        "td" | "th" => ParentRole::Cell,
        "tr" => ParentRole::TableRow,
        _ => ParentRole::FlatteningHost,
    }
}
