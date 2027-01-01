//! The owned copy of a node that host code receives, with the file of each
//! position (C2-A-142).

mod mark_ids;

use crate::ast::preorder::{self, View, WalkMut};
use crate::ast::{self, CodeBlock, Node, owned};
use crate::hash::AddrMap;
use crate::resolve::files::Files;

/// What names the file of a node's position: the arena of a supplied tree,
/// and the files of the includes a render expanded.
#[derive(Clone, Copy, Default)]
pub(crate) struct NodeOrigin<'s, 'a> {
    pub(crate) arena: Option<&'s crate::Arena>,
    pub(crate) files: Option<&'s Files<'a>>,
    /// The include file of an extension whose fallback holds the node.
    pub(crate) enclosing: Option<&'s str>,
    /// The anchor ids of the note marks, which a copy takes with it.
    pub(crate) mark_ids: Option<&'s AddrMap<usize, String>>,
    /// Whether a named slot of the node holds an expanded include.
    pub(crate) slot_include: bool,
}

impl NodeOrigin<'_, '_> {
    pub(crate) fn node(&self, node: &Node<'_>) -> owned::Node {
        let mut out = self
            .arena
            .map_or_else(|| node.owned_deep_without_files(), |arena| node.owned_deep(arena));
        if let Some(files) = self.files {
            let found = included_files(files, node);
            let enclosing = self.enclosing.map(owned::Str::from);
            stamp(&mut out, &mut found.into_iter(), enclosing.as_ref());
        }
        if let Some(marks) = self.mark_ids.filter(|marks| !marks.is_empty()) {
            mark_ids::copy(node, marks, &mut out);
        }
        out
    }

    /// The owned extension node without the lists it holds and the source of a block.
    pub(crate) fn shell(&self, node: &Node<'_>) -> owned::Node {
        match node {
            Node::BlockExtension(e) => self.node(&Node::BlockExtension(&mut ast::BlockExtension {
                attrs: e.attrs,
                dir: e.dir,
                id: e.id,
                lang: e.lang,
                name: e.name,
                pos: e.pos,
                props: e.props,
                version: e.version,
                ..Default::default()
            })),
            Node::InlineExtension(e) => {
                self.node(&Node::InlineExtension(&mut ast::InlineExtension {
                    attrs: e.attrs,
                    dir: e.dir,
                    id: e.id,
                    lang: e.lang,
                    name: e.name,
                    pos: e.pos,
                    props: e.props,
                    source: e.source,
                    version: e.version,
                    ..Default::default()
                }))
            }
            _ => self.node(node),
        }
    }

    /// The plain text of inline nodes, as an accessible name reads it.
    pub(crate) fn plain_text(&self, nodes: &[Node<'_>]) -> String {
        let nodes: Vec<owned::Node> = nodes.iter().map(|n| self.node(n)).collect();
        let mut out = String::new();
        crate::api::standard::owned_plain_text(&nodes, &mut out, 0);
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
fn included_files<'a>(files: &Files<'a>, node: &Node<'_>) -> Vec<Option<&'a str>> {
    let mut out = Vec::new();
    preorder::visit(std::slice::from_ref(node), View::Fields, |node| {
        out.push(node.pos().and_then(|pos| files.file_of_pos(pos)));
        true
    });
    out
}

/// Sets the file of each position the arena left empty: the node's own
/// include file, else the one of the nearest enclosing node, since the files
/// map indexes only the nodes a render reads (not an unused fallback).
fn stamp<'f>(
    node: &mut owned::Node,
    found: &mut impl Iterator<Item = Option<&'f str>>,
    enclosing: Option<&owned::Str>,
) {
    let mut walk = WalkMut::new(std::slice::from_mut(node), enclosing.cloned());
    while let Some((node, enclosing)) = walk.next() {
        let file = found.next().flatten();
        let mut inner = enclosing.clone();
        if let Some(Some(pos)) = node.pos_slot() {
            if pos.file.is_none() {
                pos.file = file.map(owned::Str::from).or(enclosing);
            }
            inner.clone_from(&pos.file);
        }
        walk.enter(node, View::Fields, &inner);
    }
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

/// C2-X-035: whether the fallback of an extension node stands inside an element. An empty `lang` counts.
pub(crate) fn wraps_fallback(node: &Node<'_>) -> bool {
    let lang = match node {
        Node::BlockExtension(ext) => ext.lang,
        Node::InlineExtension(ext) => ext.lang,
        _ => None,
    };
    node.attrs().is_some_and(|attrs| !attrs.is_empty()) || lang.is_some() || node.dir().is_some()
}
