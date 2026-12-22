//! C2-X-057: a claimed wiki stores one unpositioned fallback text.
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
                && ext.name == "wiki"
                && let Some(pos) = node.pos()
            {
                let src = positions.get_or_init(|| Source::original_text(source));
                labels
                    .0
                    .insert(pos.start_offset, display(ext.children, arena, src, source));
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
) -> Vec<&'a Node<'a>> {
    let mut runs = Vec::new();
    let mut separated = false;
    let mut walk = Slots::new(children, ());
    while let Some((node, ())) = walk.next() {
        match node {
            Node::Text(text) if !separated && text.value.contains('|') => {
                separated = true;
                runs.clear();
                if let Some(pos) = node.pos()
                    && let Some(raw) = source.get(pos.start()..pos.end())
                    && let Some((_, label)) = raw.split_once('|')
                    && !label.is_empty()
                {
                    let part = Text {
                        pos: Some(positions.pos(pos.end() - label.len(), pos.end())),
                        value: arena.str(label),
                        ..Default::default()
                    };
                    runs.push(&*arena.alloc(Node::Text(arena.alloc(part))));
                }
            }
            Node::Text(_)
            | Node::Mention(_)
            | Node::Tag(_)
            | Node::Code(_)
            | Node::LiteralInline(_)
            | Node::Math(_) => runs.push(node),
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
