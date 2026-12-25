//! [`LineBlockComments`] taken out of the owned tree.

use super::{Children, Document, Node, Value, Visit, visit_fields};
use crate::ast::owned::Attrs;
use crate::write::line_block_comments::LineBlockComments;
use std::collections::HashMap;

struct Strip<'a> {
    comments: &'a LineBlockComments,
    moved: HashMap<String, Node>,
}

impl Visit for Strip<'_> {
    fn attrs(&mut self, _: Option<&mut Attrs>, _: &str) {}

    fn json(&mut self, _: &mut Value, _: &str, _: &str) {}

    fn list(&mut self, nodes: &mut Children, path: &str) {
        for (index, node) in nodes.iter_mut().enumerate() {
            self.node(node, &format!("{path}/{index}"));
        }
        if let Some(steps) = self.comments.steps(path) {
            let supplied = std::mem::take(nodes);
            *nodes = (self.comments).changed(supplied, path, steps, &mut self.moved);
        }
    }

    fn node(&mut self, node: &mut Node, path: &str) {
        if let Node::Text(text) = node
            && let Some(len) = self.comments.trimmed_len(path)
        {
            let left = text.value.get(..len).unwrap_or_default().to_string();
            text.value = left.into();
        }
        if self.comments.drops_source(path) {
            match node {
                Node::InlineExtension(extension) => extension.source = None,
                Node::BlockExtension(extension) => extension.source = None,
                _ => {}
            }
        }
        visit_fields(node, path, self);
    }
}

pub(crate) fn strip_line_comments(doc: &mut Document, comments: &LineBlockComments) {
    let moved = HashMap::new();
    Strip { comments, moved }.list(&mut doc.children, "/children");
}
