//! The renderer calls of one render that run inside each other (C2-X-092).

use crate::ast::identity::Identity;
use crate::tables::EXTENSION_RENDERS;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Calls {
    open: Vec<Identity>,
    /// The nodes that reached the limit in the outermost open call.
    stopped: Vec<Identity>,
}

impl Calls {
    /// Without the second rule a renderer that returns its node twice doubles the calls at every level.
    fn refuses(&self, node: Identity) -> bool {
        let holds = |nodes: &[Identity]| nodes.iter().any(|n| n.is(node));
        self.open.len() >= EXTENSION_RENDERS || holds(&self.stopped) && holds(&self.open)
    }

    fn stop(&mut self, node: Identity) {
        if !self.stopped.iter().any(|n| n.is(node)) {
            self.stopped.push(node);
        }
    }
}

/// The open renderer calls of a host.
#[derive(Default)]
pub(super) struct OpenCalls(Rc<RefCell<Calls>>);

impl OpenCalls {
    /// Opens the call for `node`, or refuses it where it would nest too deep.
    pub(super) fn open(&self, node: Identity) -> Option<OpenCall> {
        let mut calls = self.0.borrow_mut();
        if calls.refuses(node) {
            calls.stop(node);
            return None;
        }
        calls.open.push(node);
        Some(OpenCall(Rc::clone(&self.0)))
    }
}

/// A renderer call, open until its output is written.
pub(crate) struct OpenCall(Rc<RefCell<Calls>>);

impl Drop for OpenCall {
    fn drop(&mut self) {
        let mut calls = self.0.borrow_mut();
        calls.open.pop();
        if calls.open.is_empty() {
            calls.stopped.clear();
        }
    }
}
