//! Walks over the nodes and the lists of an owned tree that can change them.

use super::{Visit, visit_fields};
use crate::ast::owned::{Attrs, Children, CitationLocator, Document, Node};

struct NodeWalk<'a> {
    visit: &'a mut dyn FnMut(&mut Node, &str) -> bool,
    done: bool,
}

impl Visit for NodeWalk<'_> {
    fn attrs(&mut self, _: Option<&mut Attrs>, _: &str) {}

    fn locator(&mut self, value: &mut CitationLocator, path: &str) {
        self.list(&mut value.children, &format!("{path}/children"));
    }

    fn list(&mut self, nodes: &mut Children, path: &str) {
        for (index, node) in nodes.iter_mut().enumerate() {
            if self.done {
                break;
            }
            self.node(node, &format!("{path}/{index}"));
        }
    }

    fn node(&mut self, node: &mut Node, path: &str) {
        if self.done {
            return;
        }
        self.done = (self.visit)(node, path);
        if !self.done {
            visit_fields(node, path, self);
        }
    }
}

/// Visit every typed node-bearing slot in source order, stopping when requested.
pub(crate) fn for_each_owned_node_mut(
    doc: &mut Document,
    visit: &mut dyn FnMut(&mut Node, &str) -> bool,
) {
    NodeWalk { visit, done: false }.list(&mut doc.children, "/children");
}

struct ListWalk<'a> {
    visit: &'a mut dyn FnMut(&mut Children, &str),
}

impl Visit for ListWalk<'_> {
    fn attrs(&mut self, _: Option<&mut Attrs>, _: &str) {}

    fn locator(&mut self, value: &mut CitationLocator, path: &str) {
        self.list(&mut value.children, &format!("{path}/children"));
    }

    fn list(&mut self, nodes: &mut Children, path: &str) {
        for (index, node) in nodes.iter_mut().enumerate() {
            self.node(node, &format!("{path}/{index}"));
        }
        (self.visit)(nodes, path);
    }
}

/// Visits every list of nodes behind the lists in it, so that `visit` can drop nodes of it.
pub(crate) fn for_each_owned_list_mut(
    doc: &mut Document,
    visit: &mut dyn FnMut(&mut Children, &str),
) {
    ListWalk { visit }.list(&mut doc.children, "/children");
}
