//! The renderer calls of one render that run inside each other (C2-X-092).

use crate::ast::identity::Identity;
use crate::hash::AddrSet;
use crate::tables::EXTENSION_RENDERS;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
pub(super) struct Calls {
    open: Vec<Identity>,
    /// The nodes that reached the limit in the outermost open call.
    stopped: AddrSet<Identity>,
}

impl Calls {
    /// Without the second rule a renderer that returns its node twice doubles the calls at every level.
    fn refuses(&self, node: Identity) -> bool {
        self.open.len() >= EXTENSION_RENDERS
            || self.stopped.contains(&node) && self.open.contains(&node)
    }
}

/// The open renderer calls of a host.
#[derive(Default)]
pub(super) struct OpenCalls(Rc<RefCell<Calls>>);

impl OpenCalls {
    /// Gives the record to a host on another thread, which puts it back with [`OpenCalls::put`].
    pub(super) fn take(&self) -> Calls {
        self.0.take()
    }

    pub(super) fn put(&self, calls: Calls) {
        self.0.replace(calls);
    }

    /// Opens the call for `node`, or refuses it where it would nest too deep.
    pub(super) fn open(&self, node: Identity) -> Option<OpenCall> {
        let mut calls = self.0.borrow_mut();
        if calls.refuses(node) {
            calls.stopped.insert(node);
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
