//! Accessible names for task boxes (C2-H-032, C2-H-174).

use super::Renderer;
use crate::ast::{Document, Node};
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
        if matches!(node, Node::Paragraph(_) | Node::Heading(_)) {
            node.for_each_child(&mut |child| collector.visit(child, 1));
            continue;
        }
        collector.visit(node, 0);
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
    fn visit(&mut self, node: &Node, depth: usize) {
        if depth > crate::resolve::WALK_CAP {
            return;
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
        self.visit_children(node, depth + 1);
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

    fn visit_children(&mut self, node: &Node, depth: usize) {
        match node {
            Node::BlockExtension(ext) => {
                for child in ext.children.iter() {
                    self.visit(child, depth);
                }
                self.visit_extension_slots(node, depth);
                for child in ext.fallback.iter() {
                    self.visit(child, depth);
                }
            }
            Node::InlineExtension(ext) => {
                for child in ext.children.iter() {
                    self.visit(child, depth);
                }
                self.visit_extension_slots(node, depth);
                for child in ext.fallback.as_deref().unwrap_or_default() {
                    self.visit(child, depth);
                }
            }
            _ => node.for_each_child(&mut |child| self.visit(child, depth)),
        }
    }

    fn visit_extension_slots(&mut self, node: &Node, depth: usize) {
        let (name, slots) = match node {
            Node::BlockExtension(ext) => (ext.name, &ext.slots),
            Node::InlineExtension(ext) => (ext.name, &ext.slots),
            _ => return,
        };
        let Some(slots) = slots.as_deref() else {
            return;
        };
        let declared = self
            .doc
            .and_then(|doc| doc.extensions)
            .and_then(|value| value.as_array())
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item["name"].as_str() == Some(name))
            })
            .and_then(|item| item["slots"].as_array());
        for key in declared
            .into_iter()
            .flatten()
            .filter_map(|item| item.as_str())
        {
            for node in crate::ast::extension::slot(slots, key).unwrap_or_default() {
                self.visit(node, depth);
            }
        }
    }
}
