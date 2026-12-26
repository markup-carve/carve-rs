//! A mirror of html5ever's stack of open elements. html5ever pops most elements without telling its sink, so
//! [`super::parse`] keeps this copy to know which token closed which element (C2-M-081).

use super::dom::Id;
use html5ever::LocalName;
use html5ever::tree_builder::Tracer;
use std::cell::RefCell;

/// Formatting elements popped while still listed as active: a copy the parser makes again starts at the start tag
/// of the one it copies.
#[derive(Default)]
pub(crate) struct Reconstructable(Vec<(Id, LocalName)>);

impl Reconstructable {
    pub(crate) fn take(&mut self, local: &LocalName) -> Option<Id> {
        let at = self.0.iter().rposition(|(_, name)| name == local)?;
        Some(self.0.remove(at).0)
    }

    /// `active` is a located element popped by another token than its own tags. Closing a cell, or another
    /// marker by its own end tag, clears the formatting elements opened inside it.
    pub(crate) fn popped(&mut self, id: Id, html: LocalName, active: bool, own_end: bool) {
        if is_formatting_marker(&html)
            && (matches!(html.as_ref(), "td" | "th" | "caption") || own_end)
        {
            self.0.retain(|&(listed, _)| listed < id);
        } else if active && is_formatting_element(&html) {
            self.0.push((id, html));
        }
    }
}

/// The handles html5ever traces: the document, then its stack bottom to top, then the active formatting elements.
#[derive(Default)]
pub(crate) struct Traced(pub(crate) RefCell<Vec<Id>>);

impl Traced {
    /// The stack bottom to `top`: what follows the document handle, up to the current node.
    pub(crate) fn open_to(self, top: Id) -> Vec<Id> {
        let mut traced = self.0.into_inner();
        let end = traced
            .iter()
            .skip(1)
            .position(|&id| id == top)
            .map_or(2, |at| at + 2);
        traced.truncate(end);
        traced.remove(0);
        traced
    }
}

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
    /// How many elements are open.
    count: usize,
    /// Elements that left the stack during the current token.
    popped: Vec<Id>,
}

impl OpenStack {
    pub(crate) fn contains(&self, id: Id) -> bool {
        self.on.get(id).copied().unwrap_or(false)
    }

    /// The number of open elements.
    pub(crate) fn len(&self) -> usize {
        self.count
    }

    /// The open elements, bottom to top.
    pub(crate) fn open(&self) -> impl Iterator<Item = Id> + '_ {
        self.items.iter().copied().filter(|&id| self.contains(id))
    }

    fn set(&mut self, id: Id, value: bool) {
        if self.on.len() <= id {
            self.on.resize(id + 1, false);
        }
        if let Some(slot) = self.on.get_mut(id) {
            self.count = self.count + usize::from(value) - usize::from(*slot);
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

    /// Pops down to `floor` or to an element `keep` accepts. False when `floor` is not on the stack.
    pub(crate) fn pop_to(&mut self, floor: Id, keep: impl Fn(Id) -> bool) -> bool {
        if !self.contains(floor) {
            return false;
        }
        while let Some(top) = self.top() {
            if top == floor || keep(top) {
                break;
            }
            self.remove(top);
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
    pub(crate) fn replace(&mut self, open: &[Id]) {
        // The bottom of the stack mostly stays as it was; only what follows the first difference moves.
        let mut kept = 0;
        let mut at = 0;
        while let (Some(&item), Some(&same)) = (self.items.get(at), open.get(kept)) {
            if self.contains(item) {
                if item != same {
                    break;
                }
                kept += 1;
            }
            at += 1;
        }
        let mut was = std::mem::take(&mut self.popped);
        let rest = self.items.split_off(at);
        was.extend(rest.iter().rev().copied().filter(|&id| self.contains(id)));
        for &id in &was {
            self.set(id, false);
        }
        let added = open.get(kept..).unwrap_or_default();
        for &id in added {
            self.set(id, true);
        }
        self.popped = was.into_iter().filter(|&id| !self.contains(id)).collect();
        self.items.extend_from_slice(added);
    }

    /// The open element on top, read without dropping closed entries.
    pub(crate) fn peek(&self) -> Option<Id> {
        self.items
            .iter()
            .rev()
            .copied()
            .find(|&id| self.contains(id))
    }

    /// Whether nothing was popped since the last [`Self::take_popped`].
    pub(crate) fn none_popped(&self) -> bool {
        self.popped.is_empty()
    }

    pub(crate) fn bottom(&self) -> Option<Id> {
        self.open().next()
    }

    /// The two lowest elements still open: `html` and, in a document, `body`.
    pub(crate) fn bottom_two(&self) -> [Option<Id>; 2] {
        let mut open = self.open();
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

    /// Returns the emptied buffer [`Self::take_popped`] handed out, so the next token reuses it.
    pub(crate) fn give_back(&mut self, emptied: Vec<Id>) {
        if self.popped.is_empty() && self.popped.capacity() < emptied.capacity() {
            self.popped = emptied;
        }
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

fn is_formatting_marker(local: &LocalName) -> bool {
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

pub(crate) fn is_table_part(local: &LocalName) -> bool {
    matches!(local.as_ref(), "tbody" | "thead" | "tfoot" | "tr")
}
