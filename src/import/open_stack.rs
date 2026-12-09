//! A mirror of html5ever's stack of open elements. html5ever pops most elements without telling its sink, so
//! [`super::parse`] keeps this copy to know which token closed which element (C2-M-081).

use super::dom::Id;
use html5ever::LocalName;
use html5ever::tree_builder::Tracer;
use std::cell::RefCell;

/// The handles html5ever traces: the document, then its stack bottom to top, then the active formatting elements.
#[derive(Default)]
pub(crate) struct Traced(pub(crate) RefCell<Vec<Id>>);

impl Tracer for Traced {
    type Handle = Id;
    fn trace_handle(&self, node: &Id) {
        self.0.borrow_mut().push(*node);
    }
}

#[derive(Default)]
pub(crate) struct OpenStack {
    /// Bottom to top. An entry whose `on` flag is off was removed from the middle and is skipped.
    items: Vec<Id>,
    on: Vec<bool>,
    /// Elements that left the stack during the current token.
    popped: Vec<Id>,
}

impl OpenStack {
    pub(crate) fn contains(&self, id: Id) -> bool {
        self.on.get(id).copied().unwrap_or(false)
    }

    fn set(&mut self, id: Id, value: bool) {
        if self.on.len() <= id {
            self.on.resize(id + 1, false);
        }
        if let Some(slot) = self.on.get_mut(id) {
            *slot = value;
        }
    }

    fn top(&mut self) -> Option<Id> {
        while let Some(&last) = self.items.last() {
            if self.contains(last) {
                return Some(last);
            }
            self.items.pop();
        }
        None
    }

    /// The element was inserted into `parent`, the current node: what was above that is closed.
    pub(crate) fn push_into(&mut self, parent: Option<Id>, child: Id) {
        if let Some(parent) = parent {
            self.pop_above(parent);
        }
        self.items.push(child);
        self.set(child, true);
    }

    /// `top` is the current node: everything above it is closed. False when `top` is not on the stack.
    pub(crate) fn pop_above(&mut self, top: Id) -> bool {
        if !self.contains(top) {
            return false;
        }
        while let Some(last) = self.top() {
            if last == top {
                break;
            }
            self.remove(last);
        }
        true
    }

    pub(crate) fn clear(&mut self) {
        while let Some(last) = self.top() {
            self.remove(last);
        }
    }

    pub(crate) fn remove(&mut self, id: Id) {
        if self.contains(id) {
            self.set(id, false);
            self.popped.push(id);
        }
    }

    /// The stack as html5ever holds it, bottom to top. What this token popped is measured against it alone,
    /// since the insertions of the adoption agency do not close the elements above them.
    pub(crate) fn replace(&mut self, open: Vec<Id>) {
        let mut was = std::mem::take(&mut self.popped);
        was.extend(
            self.items
                .iter()
                .rev()
                .copied()
                .filter(|&id| self.contains(id)),
        );
        for &id in &was {
            self.set(id, false);
        }
        for &id in &open {
            self.set(id, true);
        }
        self.popped = was.into_iter().filter(|&id| !self.contains(id)).collect();
        self.items = open;
    }

    pub(crate) fn bottom(&self) -> Option<Id> {
        self.items.iter().copied().find(|&id| self.contains(id))
    }

    /// The two lowest elements still open: `html` and, in a document, `body`.
    pub(crate) fn bottom_two(&self) -> [Option<Id>; 2] {
        let mut open = self.items.iter().copied().filter(|&id| self.contains(id));
        [open.next(), open.next()]
    }

    /// The open elements above `id`, top first.
    pub(crate) fn above(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        self.items
            .iter()
            .rev()
            .copied()
            .filter(|&other| self.contains(other))
            .take_while(move |&other| other != id)
    }

    pub(crate) fn take_popped(&mut self) -> Vec<Id> {
        std::mem::take(&mut self.popped)
    }
}

/// The HTML elements that end the default scope (C2-M-002 follows the current parsing rules, `select` included).
pub(crate) fn is_scope_boundary(local: &LocalName) -> bool {
    matches!(
        local.as_ref(),
        "applet"
            | "caption"
            | "html"
            | "marquee"
            | "object"
            | "select"
            | "table"
            | "td"
            | "template"
            | "th"
    )
}

/// The `MathML` and SVG elements that end the default scope.
pub(crate) fn is_foreign_scope_boundary(local: &LocalName) -> bool {
    matches!(
        local.as_ref(),
        "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml" | "foreignObject" | "desc" | "title"
    )
}

pub(crate) fn is_void(local: &LocalName) -> bool {
    matches!(
        local.as_ref(),
        "area"
            | "base"
            | "basefont"
            | "bgsound"
            | "br"
            | "col"
            | "embed"
            | "frame"
            | "hr"
            | "image"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

pub(crate) fn is_formatting_marker(local: &LocalName) -> bool {
    matches!(
        local.as_ref(),
        "applet" | "marquee" | "object" | "template" | "caption" | "td" | "th"
    )
}

pub(crate) fn is_formatting_element(local: &LocalName) -> bool {
    matches!(
        local.as_ref(),
        "a" | "b"
            | "big"
            | "code"
            | "em"
            | "font"
            | "i"
            | "nobr"
            | "s"
            | "small"
            | "strike"
            | "strong"
            | "tt"
            | "u"
    )
}
