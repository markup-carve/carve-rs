//! Accessible names for task boxes (C2-H-032, C2-H-174).

use super::Renderer;
use crate::ast::Node;
use crate::resolve::plain::{QuoteGlyphs, text_of_with_style};
use std::borrow::Cow;

impl Renderer<'_, '_> {
    pub(super) fn task_label(&self, children: &[Node]) -> Cow<'_, str> {
        let quotes = self
            .opts
            .smart_typography
            .then(|| self.hook.and_then(|h| h.quotes()))
            .flatten();
        let smart = self.opts.smart_typography;
        let direct = children
            .iter()
            .filter_map(|node| match node {
                Node::Paragraph(p) => Some(text_of_with_style(p.children, quotes, smart)),
                Node::Heading(h) => Some(text_of_with_style(h.children, quotes, smart)),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        if !direct.trim().is_empty() {
            return Cow::Owned(direct);
        }

        let mut collector = TaskTextCollector {
            quotes,
            smart,
            parts: Vec::new(),
        };
        for node in children {
            if matches!(node, Node::Paragraph(_) | Node::Heading(_)) {
                continue;
            }
            collector.visit(node, 0);
        }
        if !collector.parts.is_empty() {
            return Cow::Owned(collector.parts.join(" "));
        }
        let fallback = self.opts.label("task");
        if fallback.trim().is_empty() {
            Cow::Borrowed("Task")
        } else {
            Cow::Borrowed(fallback)
        }
    }
}

struct TaskTextCollector<'a> {
    quotes: Option<&'a QuoteGlyphs>,
    smart: bool,
    parts: Vec<String>,
}

impl TaskTextCollector<'_> {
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
            let text = text_of_with_style(inline, self.quotes, self.smart);
            if !text.trim().is_empty() {
                self.parts.push(text.trim().to_string());
            }
        }
        node.for_each_child(&mut |child| self.visit(child, depth + 1));
    }
}
