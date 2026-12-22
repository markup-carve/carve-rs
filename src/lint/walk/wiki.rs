//! C2-X-057/058: a claimed wiki or citation stores one unpositioned fallback text.
//! Keep the original display runs for source lint, without changing the AST.

use crate::Arena;
use crate::ast::{Document, Node, Text};
use crate::resolve::walk::Slots;
use crate::source::Source;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Labels<'a>(HashMap<u32, Vec<&'a Node<'a>>>);

impl<'a> Labels<'a> {
    pub(super) fn of(original: &'a Document<'a>, arena: &'a Arena, source: &str) -> Self {
        let mut labels = Self::default();
        let mut walk = Slots::new(original.children, ());
        let positions = std::cell::OnceCell::new();
        while let Some((node, ())) = walk.next() {
            if let Node::InlineExtension(ext) = node
                && matches!(ext.name, "wiki" | "cite")
                && let Some(pos) = node.pos()
            {
                let src = positions.get_or_init(|| Source::original_text(source));
                labels.0.insert(
                    pos.start_offset,
                    display(ext.children, arena, src, source, ext.name == "wiki"),
                );
            } else {
                walk.descend(node, ());
            }
        }
        labels
    }

    pub(super) fn get(&self, start: u32) -> Option<&[&'a Node<'a>]> {
        self.0.get(&start).map(Vec::as_slice)
    }
}

fn display<'a>(
    children: &'a [Node<'a>],
    arena: &'a Arena,
    positions: &Source<'_>,
    source: &str,
    wiki: bool,
) -> Vec<&'a Node<'a>> {
    let mut runs = Vec::new();
    let mut separated = !wiki;
    let mut text = String::new();
    let mut walk = Slots::new(children, ());
    while let Some((node, ())) = walk.next() {
        text.clear();
        if crate::resolve::plain::label_leaf(node, &mut text) {
            if !separated && text.contains('|') {
                separated = true;
                runs.clear();
                if let Some(pos) = node.pos()
                    && let Some(raw) = source.get(pos.start()..pos.end())
                    && let Some((_, label)) = text.split_once('|')
                    && !label.is_empty()
                    && let Some(at) = raw.find(&text)
                {
                    let end = pos.start() + at + text.len();
                    let part = Text {
                        pos: Some(positions.pos(end - label.len(), end)),
                        value: arena.str(label),
                        ..Default::default()
                    };
                    runs.push(&*arena.alloc(Node::Text(arena.alloc(part))));
                }
            } else if matches!(
                node,
                Node::Text(_)
                    | Node::SoftBreak(_)
                    | Node::HardBreak(_)
                    | Node::Mention(_)
                    | Node::Tag(_)
                    | Node::Code(_)
                    | Node::LiteralInline(_)
                    | Node::Math(_)
            ) {
                runs.push(node);
            }
            continue;
        }
        match node {
            Node::InlineExtension(x) if x.name == "index" => {}
            Node::FootnoteRef(_)
            | Node::InlineFootnote(_)
            | Node::Xref(_)
            | Node::RawInline(_)
            | Node::CriticComment(_)
            | Node::Comment(_)
            | Node::CitationGroup(_) => {}
            _ => walk.descend(node, ()),
        }
    }
    runs
}
