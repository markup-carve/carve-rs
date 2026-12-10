//! The owned copy of a node that host code receives, with the file of each
//! position (C2-A-142).

use crate::ast::{CodeBlock, Node, owned};
use crate::resolve::files::Files;

/// What names the file of a node's position: the arena of a supplied tree,
/// and the files of the includes a render expanded.
#[derive(Clone, Copy, Default)]
pub(crate) struct NodeOrigin<'s, 'a> {
    pub(crate) arena: Option<&'s crate::Arena>,
    pub(crate) files: Option<&'s Files<'a>>,
}

impl NodeOrigin<'_, '_> {
    pub(crate) fn node(&self, node: &Node<'_>) -> owned::Node {
        let mut out = self
            .arena
            .map_or_else(|| node.owned(), |arena| node.owned_in(arena));
        if let Some(files) = self.files {
            let mut found = Vec::new();
            included_files(files, node, &mut found);
            stamp(&mut out, &mut found.into_iter());
        }
        out
    }

    pub(crate) fn code_block(&self, node: &CodeBlock<'_>) -> owned::CodeBlock {
        let mut out = self
            .arena
            .map_or_else(|| node.owned(), |arena| node.owned_in(arena));
        let file = self
            .files
            .zip(node.pos.as_ref())
            .and_then(|(files, pos)| files.file_of_pos(pos));
        if let (Some(file), Some(pos)) = (file, out.pos.as_mut()) {
            pos.file.get_or_insert_with(|| file.into());
        }
        out
    }
}

/// The include file of `node` and its descendants, depth first; the owned
/// copy visits its slots in the same order.
fn included_files<'a>(files: &Files<'a>, node: &Node<'_>, out: &mut Vec<Option<&'a str>>) {
    out.push(node.pos().and_then(|pos| files.file_of_pos(pos)));
    node.for_each_child(&mut |child| included_files(files, child, out));
}

fn stamp<'f>(node: &mut owned::Node, found: &mut impl Iterator<Item = Option<&'f str>>) {
    let file = found.next().flatten();
    if let (Some(file), Some(Some(pos))) = (file, node.pos_slot()) {
        pos.file.get_or_insert_with(|| file.into());
    }
    node.for_each_child_mut(&mut |child| stamp(child, found));
}
