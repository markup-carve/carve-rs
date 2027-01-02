//! The comparison that lets `lint --fix` move the options of a code fence (C2-T-049).
use super::{EncodeOptions, Tree, clear_node_positions, encode_tree_with};
use crate::ast::owned::{Attrs, Document, Node};
use std::collections::BTreeMap;

/// Whether `read` is `tree` with these attributes added to the code blocks that start at their offsets. Positions do not
/// count.
pub(crate) fn adds_only_code_attrs(
    tree: &Tree,
    added: &BTreeMap<usize, Attrs>,
    read: &Tree,
) -> bool {
    let expected = unplaced(tree, added);
    let read = unplaced(read, &BTreeMap::new());
    // The data of an extension may hold positions too, which only the JSON form leaves out.
    let text = |tree| encode_tree_with(tree, EncodeOptions { positions: false });
    expected.document() == read.document() || text(&expected) == text(&read)
}

fn unplaced(tree: &Tree, added: &BTreeMap<usize, Attrs>) -> Tree {
    let mut copy = tree.clone_for_write_repair();
    copy.document.with_mut(|document: &mut Document| {
        document.src_byte_length = None;
        document.pos = None;
        for node in &mut *document.children {
            if !added.is_empty() {
                add(node, added);
            }
            clear_node_positions(node);
        }
    });
    copy
}

fn add(node: &mut Node, added: &BTreeMap<usize, Attrs>) {
    if let Node::CodeBlock(code) = node
        && let Some(pos) = code.pos.as_ref().filter(|pos| pos.file.is_none())
        && let Some(own) = added
            .get(&(pos.start_offset as usize))
            .filter(|own| !own.is_empty())
    {
        code.attrs.get_or_insert_default().merge(own.clone());
    }
    node.for_each_child_mut(&mut |child| add(child, added));
}
