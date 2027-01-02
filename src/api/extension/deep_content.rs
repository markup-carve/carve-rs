//! The content of renderers that call each other takes stack frames at each level, and each level can nest 256 output
//! nodes of its own. From some levels on a thread with a deep stack writes it, so the limit of C2-X-092 is reached first.

use super::render_context::CallState;
use super::{Content, Host};
use crate::api::deep_view::on_deep_stack;
use crate::api::standard::UsedIds;
use crate::html::TreeParts;
use crate::resolve::{fragment, plain, view};
use crate::snippet::expand::{self, Kept};
use std::cell::{Cell, RefCell};

/// The levels the stack of the caller holds.
const LEVELS: usize = 8;

impl Host<'_> {
    /// Writes content and counts the content around it.
    pub(super) fn nested_content(&self, content: &Content, kept: Option<&mut Kept>) -> TreeParts {
        let level = self.nested.get();
        self.nested.set(level + 1);
        let parts = if level == LEVELS {
            self.deep_content(content, kept)
        } else {
            self.content(content, kept)
        };
        self.nested.set(level);
        parts
    }

    /// [`Host::content`] on a deep stack, by a host that goes on with the state of this one.
    fn deep_content(&self, content: &Content, kept: Option<&mut Kept>) -> TreeParts {
        let ids = self.call.take_ids();
        let calls = self.open.take();
        let enclosing = self.enclosing.borrow().clone();
        let scope = fragment::Scope::current();
        let view = view::Running::current();
        let (smart, quotes) = plain::text_typography();
        let budget = expand::budget();
        let (registry, standard, fields, opts) =
            (self.registry, self.standard, self.fields, self.opts);
        let (declared, escape_opaque) = (self.declared, self.escape_opaque);
        let write = move || {
            let host = Host {
                registry,
                standard,
                fields,
                quotes: fields.quote_glyphs(),
                opts,
                call: CallState::new(opts, Some(ids), &UsedIds::default),
                open: super::OpenCalls::default(),
                nested: Cell::new(LEVELS + 1),
                enclosing: RefCell::new(enclosing),
                declared,
                escape_opaque,
            };
            host.open.put(calls);
            let parts = host.content(content, kept);
            (parts, host.call.take_ids(), host.open.take())
        };
        let write = move || {
            let write = || plain::with_text_typography(smart, quotes.as_ref(), write);
            Ok(scope.run(|| view.run(|| expand::with_budget(budget, write))))
        };
        // The scope goes along, so it does not keep the run on this stack.
        let (parts, ids, calls) = fragment::suspended(|| on_deep_stack(write)).unwrap_or_default();
        self.call.ids.replace(Some(ids));
        self.open.put(calls);
        parts
    }
}
