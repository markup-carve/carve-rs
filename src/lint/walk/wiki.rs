//! C2-X-057/058: a claimed wiki or citation stores one unpositioned fallback text.
//! Keep the original display runs for source lint, without changing the AST.

use crate::Arena;
use crate::api::LintExtension;
use crate::ast::{Code, Document, LiteralInline, Math, Node, Text};
use crate::resolve::walk::Slots;
use crate::source::Source;
use std::cell::OnceCell;
use std::collections::HashMap;

pub(super) struct Labels<'a, 's> {
    bodies: HashMap<u32, &'a [Node<'a>]>,
    emptied: Vec<&'static str>,
    arena: &'a Arena,
    source: &'s str,
    positions: OnceCell<Source<'s>>,
}

pub(super) struct Run<'a> {
    pub(super) index: u32,
    pub(super) node: &'a Node<'a>,
}

impl<'a, 's> Labels<'a, 's> {
    pub(super) fn of(
        original: &'a Document<'a>,
        arena: &'a Arena,
        source: &'s str,
        extensions: &[LintExtension],
    ) -> Self {
        let mut bodies = HashMap::new();
        let mut walk = Slots::new(original.children, ());
        while let Some((node, ())) = walk.next() {
            if let Node::InlineExtension(ext) = node
                && matches!(ext.name, "wiki" | "cite")
                && let Some(pos) = node.pos()
            {
                bodies.insert(pos.start_offset, &*ext.children);
            }
            // An unregistered outer spelling may contain a claimed inner label.
            walk.descend(node, ());
        }
        Self {
            bodies,
            emptied: extensions.iter().filter_map(emptied).collect(),
            arena,
            source,
            positions: OnceCell::new(),
        }
    }

    pub(super) fn get(&self, start: u32, wiki: bool) -> Option<Vec<Run<'a>>> {
        let mut walk = Slots::new(self.bodies.get(&start).copied()?, 0);
        let mut runs = Vec::new();
        let mut separated = !wiki;
        let mut text = String::new();
        let (mut index, mut previous) = (0, 0);
        while let Some((node, parent)) = walk.next() {
            // C2-W-140: leave a gap for every skipped node and change of parent.
            index += 1 + u32::from(parent != previous);
            previous = parent;
            text.clear();
            if crate::resolve::plain::label_leaf(node, &mut text) {
                if !separated && let Some((_, label)) = text.split_once('|') {
                    separated = true;
                    runs.clear();
                    if let Some(part) = self.suffix(node, label) {
                        runs.push(Run { index, node: part });
                    }
                } else if source_leaf(node) {
                    runs.push(Run { index, node });
                }
                continue;
            }
            match node {
                Node::InlineExtension(x) if x.name == "index" || self.emptied.contains(&x.name) => {}
                Node::FootnoteRef(_)
                | Node::InlineFootnote(_)
                | Node::Xref(_)
                | Node::RawInline(_)
                | Node::CriticComment(_)
                | Node::Comment(_)
                | Node::CitationGroup(_) => {}
                _ => walk.descend(node, index),
            }
        }
        Some(runs)
    }

    fn suffix(&self, node: &Node<'_>, label: &str) -> Option<&'a Node<'a>> {
        if label.is_empty() {
            return None;
        }
        // Escapes change the decoded length, but the pipe is one physical byte.
        let span = node.pos()?;
        let raw = self.source.get(span.start()..span.end())?;
        let start = span.start() + raw.find('|')? + 1;
        let positions = self
            .positions
            .get_or_init(|| Source::original_text(self.source));
        let pos = Some(positions.pos(start, span.end()));
        let value = self.arena.str(label);
        let part = match node {
            Node::Text(_) => Node::Text(self.arena.alloc(Text {
                pos,
                value,
                ..Default::default()
            })),
            Node::Code(_) => Node::Code(self.arena.alloc(Code {
                // A clipped span has no opening ticks. Keep the separator as
                // its boundary so literal display ticks cannot reopen it.
                pos: Some(positions.pos(
                    start - 1,
                    span.start() + crate::inline::code_span(raw, 0).end,
                )),
                value,
                ..Default::default()
            })),
            Node::LiteralInline(_) => Node::LiteralInline(self.arena.alloc(LiteralInline {
                pos,
                value,
                ..Default::default()
            })),
            Node::Math(m) => Node::Math(self.arena.alloc(Math {
                pos,
                value,
                display: m.display,
                ..Default::default()
            })),
            _ => return None,
        };
        Some(self.arena.alloc(part))
    }
}

/// The source name of a matcher that claims before the label does and moves
/// its content out of `children`, so the label reads no text there.
fn emptied(extension: &LintExtension) -> Option<&'static str> {
    match extension.as_str() {
        "carve.term" | "carve.glossary" => Some("term"),
        "carve.colorSwatch" => Some("color"),
        "carve.references" => Some("cite"),
        _ => None,
    }
}

fn source_leaf(node: &Node<'_>) -> bool {
    matches!(
        node,
        Node::Text(_)
            | Node::SoftBreak(_)
            | Node::HardBreak(_)
            | Node::Mention(_)
            | Node::Tag(_)
            | Node::Code(_)
            | Node::LiteralInline(_)
            | Node::Math(_)
    )
}
