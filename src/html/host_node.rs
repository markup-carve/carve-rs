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
    /// The include file of an extension whose fallback holds the node.
    pub(crate) enclosing: Option<&'s str>,
}

impl NodeOrigin<'_, '_> {
    pub(crate) fn node(&self, node: &Node<'_>) -> owned::Node {
        let mut out = self
            .arena
            .map_or_else(|| node.owned(), |arena| node.owned_in(arena));
        if let Some(files) = self.files {
            let mut found = Vec::new();
            included_files(files, node, &mut found);
            let enclosing = self.enclosing.map(owned::Str::from);
            stamp(&mut out, &mut found.into_iter(), enclosing.as_ref());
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
            .and_then(|(files, pos)| files.file_of_pos(pos))
            .or(self.enclosing);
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

/// Sets the file of each position the arena left empty: the node's own
/// include file, else the one of the nearest enclosing node, since the files
/// map indexes only the nodes a render reads (not an unused fallback).
fn stamp<'f>(
    node: &mut owned::Node,
    found: &mut impl Iterator<Item = Option<&'f str>>,
    enclosing: Option<&owned::Str>,
) {
    let file = found.next().flatten();
    let mut inner = enclosing.cloned();
    if let Some(Some(pos)) = node.pos_slot() {
        if pos.file.is_none() {
            pos.file = file.map(owned::Str::from).or_else(|| enclosing.cloned());
        }
        inner.clone_from(&pos.file);
    }
    node.for_each_child_mut(&mut |child| stamp(child, found, inner.as_ref()));
}

/// The caption-free node a captioned extension's renderer receives
/// (C2-X-082): no `attrs` but the kept extension options, no `lang` or `dir`,
/// no caption on the fenced block, and the inner block's first line.
pub(crate) fn caption_free(
    mut node: owned::Node,
    kept: &crate::ast::Attrs<'_>,
    start_line: Option<u32>,
) -> owned::Node {
    if let owned::Node::BlockExtension(ext) = &mut node {
        ext.attrs = (!kept.is_empty()).then(|| Box::new(kept.owned()));
        ext.lang = None;
        ext.dir = None;
        if let Some(owned::Node::CodeBlock(code)) = ext.fallback.first_mut() {
            code.caption = None;
        }
        if let (Some(line), Some(pos)) = (start_line, ext.pos.as_mut()) {
            pos.start_line = line;
        }
    }
    node
}
