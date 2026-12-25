//! The texts of flattened cells that hold a line feed, which only a delimited table keeps.

use super::Out;
use crate::ast::NodeKind;
use crate::hash::AddrMap;
use crate::write::node::{N, for_each_slot, has, id, kind, s, text};
use crate::write::source_places::is_written;
use crate::write::state::{Writer, lose_at};

/// The content of the cells that may hold a text with a line feed, by the id of the table.
pub(super) type LineFeeds<'t> = AddrMap<usize, Vec<N<'t>>>;

fn holds_line_feed(node: N<'_>) -> bool {
    kind(node) == NodeKind::Text && text(node).contains('\n')
}

/// The node of the tree that `node` is, where it is a text with a line feed or may hold one in its slots.
pub(super) fn line_feed_node<'t>(node: &Out<'t>) -> Option<N<'t>> {
    match *node {
        Out::Kept(node)
            if holds_line_feed(node)
                || matches!(kind(node), NodeKind::Ruby | NodeKind::InlineExtension) =>
        {
            Some(node)
        }
        _ => None,
    }
}

/// Reports each text of `contents` whose table the source holds without its line feeds.
pub(super) fn lose_line_feeds<'t>(w: &mut Writer<'t>, doc: N<'t>, contents: &LineFeeds<'t>) {
    if contents.is_empty() {
        return;
    }
    for table in written(w, doc, |node| kind(node) == NodeKind::Table) {
        let is_delimited = w.sources.delimited_tables.contains(&id(table));
        for node in contents.get(&id(table)).into_iter().flatten() {
            for node in written(w, *node, holds_line_feed) {
                // C2-B-218: a quoted cell keeps its line feeds, but not a carriage return.
                if !is_delimited || text(node).contains('\r') {
                    lose_at(w, node, Some("value"), text(node).find('\n'));
                }
            }
        }
    }
}

/// The nodes from `root` down that the source holds and `is_wanted` takes. An extension writes its source, or its
/// fallback where it is lost.
fn written<'t>(w: &Writer<'t>, root: N<'t>, is_wanted: impl Fn(N<'t>) -> bool) -> Vec<N<'t>> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if is_wanted(node) {
            found.push(node);
        }
        let is_extension = is_qualified_extension(node);
        let is_lost = w.sp.lost.contains_place(id(node), None);
        if is_extension && !is_lost && !w.sources.gives_fallback(node) {
            continue;
        }
        let falls_back = is_extension && has(node, "fallback");
        for_each_slot(node, false, &mut |nodes, slot, _| {
            if is_written(kind(node), slot, falls_back) {
                pending.extend(nodes.iter());
            }
        });
    }
    found
}

fn is_qualified_extension(node: N<'_>) -> bool {
    match kind(node) {
        NodeKind::BlockExtension => true,
        NodeKind::InlineExtension => s(node, "name").is_some_and(|name| name.contains('.')),
        _ => false,
    }
}
