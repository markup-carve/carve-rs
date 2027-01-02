//! The comparison that lets `lint --fix` move the options of a code fence (C2-T-049).
use super::{EncodeOptions, Tree, clear_node_positions, encode_tree_with};
use crate::ast::owned::{Attrs, Document, Node};
use std::collections::{BTreeMap, BTreeSet};

/// Whether `read` is `tree` with these attributes added to the code blocks that start at their offsets. Positions do not
/// count.
pub(crate) fn adds_only_code_attrs(
    tree: &Tree,
    added: &BTreeMap<usize, Attrs>,
    read: &Tree,
) -> bool {
    let mut edit = Edit {
        added,
        extensions: 0,
        edited: BTreeSet::new(),
    };
    let expected = unplaced(tree, |node| {
        edit.add(node);
    });
    let (mut next, edited) = (0, edit.edited);
    let read = unplaced(read, |node| clear_bodies(node, &edited, &mut next));
    // The data of an extension may hold positions too, which only the JSON form leaves out.
    let text = |tree| encode_tree_with(tree, EncodeOptions { positions: false });
    expected.document() == read.document() || text(&expected) == text(&read)
}

fn unplaced(tree: &Tree, mut change: impl FnMut(&mut Node)) -> Tree {
    let mut copy = tree.clone_for_write_repair();
    copy.document.with_mut(|document: &mut Document| {
        document.src_byte_length = None;
        document.pos = None;
        for node in &mut *document.children {
            change(node);
            clear_node_positions(node);
        }
    });
    copy
}

struct Edit<'a> {
    added: &'a BTreeMap<usize, Attrs>,
    /// The block extensions so far.
    extensions: usize,
    /// Those around a code block that gets attributes. Their source text holds the edit too, so it is left out: the tree
    /// has the blocks that it reads as.
    edited: BTreeSet<usize>,
}

impl Edit<'_> {
    /// Whether the node is or holds a code block that got attributes.
    fn add(&mut self, node: &mut Node) -> bool {
        let extension = self.extensions;
        self.extensions += usize::from(matches!(node, Node::BlockExtension(_)));
        let mut changed = false;
        if let Node::CodeBlock(code) = node
            && let Some(pos) = code.pos.as_ref().filter(|pos| pos.file.is_none())
            && let Some(own) = self.added.get(&(pos.start_offset as usize))
        {
            changed = true;
            if !own.is_empty() {
                code.attrs.get_or_insert_default().merge(own.clone());
            }
        }
        each_child(node, &mut |child| changed |= self.add(child));
        if changed && clear_body(node) {
            self.edited.insert(extension);
        }
        changed
    }
}

/// Clears the source text of the block extensions with these numbers.
fn clear_bodies(node: &mut Node, edited: &BTreeSet<usize>, next: &mut usize) {
    if matches!(node, Node::BlockExtension(_)) {
        if edited.contains(next) {
            clear_body(node);
        }
        *next += 1;
    }
    if !edited.is_empty() {
        each_child(node, &mut |child| clear_bodies(child, edited, next));
    }
}

/// The children, and the nodes in the slots of a block extension, which hold its body once more.
fn each_child(node: &mut Node, visit: &mut dyn FnMut(&mut Node)) {
    node.for_each_child_mut(&mut |child| visit(child));
    if let Node::BlockExtension(extension) = node {
        let Some(slots) = &mut extension.slots else {
            return;
        };
        for slot in slots.iter_mut() {
            slot.nodes.iter_mut().for_each(&mut *visit);
        }
    }
}

fn clear_body(node: &mut Node) -> bool {
    let Node::BlockExtension(extension) = node else {
        return false;
    };
    let source = extension.source.as_mut();
    source.map(|source| source.body = "".into()).is_some()
}
