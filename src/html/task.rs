//! Accessible names for task boxes (C2-H-032, C2-H-174).

use super::Renderer;
use crate::ast::preorder::{View, Walk};
use crate::ast::{Document, Node};
use crate::include::is_definition;
use crate::resolve::plain::{QuoteGlyphs, text_of_with_style};
use std::borrow::Cow;

/// The plain text of blocks, as the running render writes it: that of their leaves, joined by spaces.
pub(crate) fn blocks_text(nodes: &[Node]) -> String {
    let smart = crate::resolve::plain::generated_smart();
    text_of_blocks(nodes, None, None, smart)
}

fn text_of_blocks(
    nodes: &[Node],
    doc: Option<&Document>,
    quotes: Option<&QuoteGlyphs>,
    smart: bool,
) -> String {
    let direct = nodes
        .iter()
        .filter_map(|node| match node {
            Node::Paragraph(p) => Some(text_of_with_style(p.children, quotes, smart)),
            Node::Heading(h) => Some(text_of_with_style(h.children, quotes, smart)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    if !direct.trim().is_empty() {
        return direct;
    }

    let mut collector = TaskTextCollector {
        doc,
        quotes,
        smart,
        text: String::new(),
    };
    for node in nodes {
        let mut walk = Walk::new(std::slice::from_ref(node), ());
        if matches!(node, Node::Paragraph(_) | Node::Heading(_)) {
            walk.next();
            walk.enter(node, View::Fields, &());
        }
        collector.visit(walk);
    }
    collector.text
}

impl Renderer<'_, '_> {
    pub(super) fn task_label(&self, children: &[Node]) -> Cow<'_, str> {
        let quotes = self
            .opts
            .smart_typography
            .then(|| self.hook.and_then(|h| h.quotes()))
            .flatten();
        let smart = self.opts.smart_typography;
        let text = text_of_blocks(children, Some(self.doc), quotes, smart);
        if !text.is_empty() {
            return Cow::Owned(text);
        }
        let fallback = self.opts.label("task");
        if fallback.trim().is_empty() {
            Cow::Borrowed("Task")
        } else {
            Cow::Borrowed(fallback)
        }
    }
}

struct TaskTextCollector<'r, 'a> {
    doc: Option<&'r Document<'a>>,
    quotes: Option<&'r QuoteGlyphs>,
    smart: bool,
    text: String,
}

impl TaskTextCollector<'_, '_> {
    fn visit(&mut self, mut walk: Walk<'_, Node<'_>, ()>) {
        while let Some((node, ())) = walk.next() {
            // One that an include brings in gives the name no text.
            if is_definition(node) {
                continue;
            }
            let inline = match node {
                Node::Paragraph(p) => Some(&*p.children),
                Node::Heading(h) => Some(&*h.children),
                Node::Line(l) => Some(&*l.children),
                Node::CellParagraph(p) => Some(&*p.children),
                Node::DefinitionTerm(t) => Some(&*t.children),
                Node::LeafExtension(e) => Some(&*e.children),
                _ => None,
            };
            if let Some(inline) = inline {
                self.append_inline(inline);
            }
            self.visit_title(node);
            self.enter(node, &mut walk);
        }
    }

    fn visit_title(&mut self, node: &Node) {
        let title = match node {
            Node::Admonition(n) => n.title.as_deref(),
            Node::CodeBlock(n) => n.title.as_deref(),
            Node::Directive(n) => n.title.as_deref(),
            Node::Div(n) => n.title.as_deref(),
            _ => None,
        };
        if let Some(title) = title {
            self.append_inline(title);
        }
    }

    fn append_inline(&mut self, inline: &[Node]) {
        let text = text_of_with_style(inline, self.quotes, self.smart);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            if !self.text.is_empty() {
                self.text.push(' ');
            }
            self.text.push_str(trimmed);
        }
    }

    /// The children of an extension come first, then its declared slots and its fallback.
    fn enter<'r, 'a>(&self, node: &'r Node<'a>, walk: &mut Walk<'r, Node<'a>, ()>) {
        let (name, children, slots, fallback) = match node {
            Node::BlockExtension(ext) => {
                (ext.name, &*ext.children, &ext.slots, Some(&*ext.fallback))
            }
            Node::InlineExtension(ext) => (
                ext.name,
                &*ext.children,
                &ext.slots,
                ext.fallback.as_deref(),
            ),
            _ => return walk.enter(node, View::Fields, &()),
        };
        walk.list(fallback.unwrap_or_default(), ());
        if let Some(slots) = slots.as_deref() {
            for key in self.declared(name).iter().rev().filter_map(|k| k.as_str()) {
                walk.list(
                    crate::ast::extension::slot(slots, key).unwrap_or_default(),
                    (),
                );
            }
        }
        walk.list(children, ());
    }

    fn declared(&self, name: &str) -> &[serde_json::Value] {
        self.doc
            .and_then(|doc| doc.extensions)
            .and_then(|value| value.as_array())
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item["name"].as_str() == Some(name))
            })
            .and_then(|item| item["slots"].as_array())
            .map_or(&[], Vec::as_slice)
    }
}
