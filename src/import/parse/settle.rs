//! After each token: bring the open-element mirror to html5ever's stack and end what the token popped
//! (C2-M-081).

use super::{
    Current, Id, LocalName, Located, TokenSink, Traced, is_foreign_scope_boundary,
    is_formatting_element, is_scope_boundary, is_void, local_name,
};

impl Located {
    /// A character token that created and popped nothing leaves the stack as it was: the tree
    /// builder changes the stack for text only by creating elements or through `pop`.
    pub(super) fn text_kept_stack(&self) -> bool {
        let t = &self.t;
        let kept = matches!(t.current.get(), Current::Chars(..))
            && t.created.borrow().is_empty()
            && t.adoption_copies.get() == 0
            && !t.misplaced.get()
            && t.stack.borrow().none_popped();
        debug_assert!(!kept || self.current_node() == t.stack.borrow().peek());
        kept
    }

    /// After a token: locate the elements it created and end the ones it popped.
    pub(super) fn settle(&self) {
        let t = &self.t;
        let mut created = std::mem::take(&mut *t.created.borrow_mut());
        let adoption_copies = t.adoption_copies.replace(0);
        let own = self.locate_own(&created);
        let current = t.current.get();
        let formatting_end = matches!(current, Current::End(..))
            && t.current_name
                .borrow()
                .as_ref()
                .is_some_and(is_formatting_element);
        let rearranged = t.misplaced.replace(false)
            || adoption_copies > 0
            || (formatting_end && !created.is_empty());
        let mut popped = self.update_stack(rearranged);
        if let (Current::End(start, end), Some(name)) = (current, t.current_name.borrow().as_ref())
        {
            self.end_root(name, start, end);
        }
        // The adoption agency of a formatting end tag makes only copies; that of a start tag makes the first ones.
        let adopted = if formatting_end {
            created.len()
        } else {
            adoption_copies
        };
        let replacements = self.replacements(created.get(..adopted).unwrap_or_default());
        for &id in &popped {
            self.end_popped(id, own, &replacements);
        }
        popped.clear();
        t.stack.borrow_mut().give_back(popped);
        for &copy in created.get(adopted..).unwrap_or_default() {
            if Some(copy) != own
                && let Some(local) = self.tb.sink.html_local(copy)
                && is_formatting_element(&local)
            {
                self.tb.sink.reopen(copy, &local);
                if !t.stack.borrow().contains(copy) {
                    // Popped again by the same token: the adoption agency of `<nobr>`.
                    self.end_popped(copy, own, &[]);
                }
            }
        }
        created.clear();
        *t.created.borrow_mut() = created;
    }

    /// Brings the mirror to html5ever's stack and returns what the token popped, top first.
    fn update_stack(&self, rearranged: bool) -> Vec<Id> {
        let top = self.current_node();
        let mut stack = self.t.stack.borrow_mut();
        let known = match top {
            None => {
                stack.clear();
                true
            }
            Some(top) => !rearranged && stack.pop_above(top),
        };
        if !known {
            stack.replace(&self.traced_stack(top));
        }
        stack.take_popped()
    }

    /// The names of the copies the adoption agency put on the stack in place of the elements it read.
    fn replacements(&self, copies: &[Id]) -> Vec<LocalName> {
        let stack = self.t.stack.borrow();
        copies
            .iter()
            .filter(|&&id| stack.contains(id))
            .filter_map(|&id| self.tb.sink.local(id))
            .collect()
    }

    fn ends_scope(&self, id: Id) -> bool {
        let sink = &self.tb.sink;
        match sink.html_local(id) {
            Some(html) => is_scope_boundary(&html),
            None => sink
                .local(id)
                .is_some_and(|l| is_foreign_scope_boundary(&l)),
        }
    }

    /// parse5 never pops `body` and `html` before the end of the input; their end tags end them in place.
    fn end_root(&self, name: &LocalName, start: usize, end: usize) {
        if *name != local_name!("body") && *name != local_name!("html") {
            return;
        }
        let roots = self.t.stack.borrow().bottom_two();
        let named = |id: Option<Id>, local: LocalName| {
            id.filter(|&id| self.tb.sink.html_local(id) == Some(local))
        };
        let html = named(roots[0], local_name!("html"));
        let body = named(roots[1], local_name!("body"));
        // Both end tags act only while `body` is in scope, so not in a frameset.
        let Some(body_id) = body else {
            return;
        };
        if self
            .t
            .stack
            .borrow()
            .above(body_id)
            .any(|id| self.ends_scope(id))
        {
            return;
        }
        let ends: [(Option<Id>, usize, bool); 2] = if *name == local_name!("body") {
            [(body, end, false), (None, end, false)]
        } else if *name == local_name!("html") && html.is_some() {
            [(html, end, false), (body, start, true)]
        } else {
            return;
        };
        let mut nodes = self.tb.sink.nodes.borrow_mut();
        for (id, at, only_open) in ends {
            if let Some(node) = id.and_then(|id| nodes.get_mut(id))
                && (node.open || !only_open)
            {
                if at == end {
                    node.close_at(start, end);
                } else {
                    node.end_at(at);
                }
            }
        }
    }

    /// The element of a start tag is the last one the token created under its name: the adoption agency and
    /// the reconstruction of formatting elements come before it.
    fn locate_own(&self, created: &[Id]) -> Option<Id> {
        let Current::Start(s, e) = self.t.current.get() else {
            return None;
        };
        let name = self.t.current_name.borrow();
        let own = created
            .iter()
            .rev()
            .copied()
            .find(|&id| self.tb.sink.local_is(id, name.as_ref()))?;
        if let Some(n) = self.tb.sink.nodes.borrow_mut().get_mut(own) {
            n.span = Some((s, e));
            n.open = true;
        }
        Some(own)
    }

    /// The tree builder's current node, read through the one query that hands it to the sink.
    fn current_node(&self) -> Option<Id> {
        let sink = &self.tb.sink;
        sink.probed.set(None);
        sink.probing.set(true);
        self.tb
            .adjusted_current_node_present_but_not_in_html_namespace();
        sink.probing.set(false);
        let node = sink.probed.take();
        if node.is_some() && node == self.t.context.get() {
            return self.t.stack.borrow().bottom();
        }
        node
    }

    /// The stack of open elements read whole, for a token that rearranged its middle.
    fn traced_stack(&self, top: Option<Id>) -> Vec<Id> {
        let traced = Traced::default();
        self.tb.trace_handles(&traced);
        top.map_or_else(Vec::new, |top| traced.open_to(top))
    }

    /// C2-M-081, as parse5 locates it: an element popped by its own end tag ends with that tag, one popped by
    /// another token ends where that token starts, and an element that was never pushed ends with its start tag.
    fn end_popped(&self, id: Id, own: Option<Id>, replacements: &[LocalName]) {
        let sink = &self.tb.sink;
        let Some(local) = sink.local(id) else {
            return;
        };
        let by_name = self.t.current_name.borrow().as_ref() == Some(&local);
        let end = self.popped_end(id, own, by_name, replacements.contains(&local));
        let mut nodes = sink.nodes.borrow_mut();
        let Some(node) = nodes.get_mut(id) else {
            return;
        };
        let located = node.open;
        match end {
            Some(end) => {
                if let Current::End(start, token_end) = self.t.current.get()
                    && by_name
                    && end == token_end
                {
                    node.close_at(start, end);
                } else {
                    node.end_at(end);
                }
            }
            None => node.open = false,
        }
        drop(nodes);
        if let Some(html) = sink.html_local(id) {
            let own_end = matches!(self.t.current.get(), Current::End(..)) && by_name;
            self.t
                .reconstructable
                .borrow_mut()
                .popped(id, html, located && !by_name, own_end);
        }
    }

    /// Where a popped element ends, or `None` when it keeps the end of its start tag.
    fn popped_end(&self, id: Id, own: Option<Id>, by_name: bool, copied: bool) -> Option<usize> {
        match self.t.current.get() {
            Current::End(_, e) if by_name => Some(e),
            // The adoption agency replaces an element with a copy without popping it.
            _ if copied && !by_name => None,
            // parse5 never pushes a void or self-closing element.
            _ if Some(id) == own
                && self
                    .tb
                    .sink
                    .html_local(id)
                    .is_none_or(|html| is_void(&html)) =>
            {
                None
            }
            Current::Chars(start, end)
                if self.tb.sink.html_local(id) == Some(local_name!("head")) =>
            {
                let source = self.t.input.get(start..end).unwrap_or("");
                let kept = source
                    .as_bytes()
                    .iter()
                    .take_while(|&&byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
                    .count();
                Some(start + kept)
            }
            Current::Start(s, _)
            | Current::End(s, _)
            | Current::Other(s, _)
            | Current::Chars(s, _) => Some(s),
            Current::None => Some(self.t.input.len()),
        }
    }
}
