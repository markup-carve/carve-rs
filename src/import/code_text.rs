//! The text of `<pre>` and of a code span (C2-M-022, C2-M-030, C2-M-045).

use super::dom::{Id, Kind};
use super::{Cx, attrs};

/// C2-M-022: what a `<br>` inside code reads as.
#[derive(Clone, Copy)]
pub(super) enum CodeBreak {
    /// In `<pre>`.
    LineFeed,
    /// In a code span, which has no line of its own.
    Space,
}

impl CodeBreak {
    const fn char(self) -> char {
        match self {
            Self::LineFeed => '\n',
            Self::Space => ' ',
        }
    }
}

impl Cx {
    /// C2-M-066: raw descendants inside code can hold active HTML, so text flattening must respect the raw policy.
    /// C2-M-022: a `<br>` reads as `line_break`, with no report.
    pub(super) fn code_value(&mut self, id: Id, line_break: CodeBreak) -> String {
        let mut out = String::new();
        // The flag marks a node inside raw content that is kept: its text is read with no further report.
        let mut pending = vec![(id, false)];
        while let Some((node, in_raw)) = pending.pop() {
            match &self.dom.node(node).kind {
                Kind::Text(value) => out.push_str(value),
                Kind::Comment(_) if !in_raw => {
                    self.keeps_raw(node);
                }
                Kind::Element { .. } if self.dom.is(node, "br") => {
                    out.push(line_break.char());
                }
                Kind::Element { .. } => {
                    let raw = !in_raw && self.is_raw_in_code(node);
                    if !raw || self.keeps_raw(node) {
                        let children = self.dom.children(node).iter().rev();
                        pending.extend(children.map(|&child| (child, in_raw || raw)));
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Whether the raw policy decides on the text of an element inside code.
    fn is_raw_in_code(&self, id: Id) -> bool {
        self.dom.is(id, "input")
            || attrs::is_raw_span(&self.dom, id)
            || attrs::treatment(&self.dom, id) == attrs::Treatment::Raw
    }

    /// Whether `code_value` reads a `<br>` in the element.
    pub(super) fn code_holds_break(&self, id: Id) -> bool {
        let mut pending = vec![id];
        while let Some(node) = pending.pop() {
            if self.dom.is(node, "br") {
                return true;
            }
            if self.raw_html || !self.dom.is_element(node) || !self.is_raw_in_code(node) {
                pending.extend(self.dom.children(node));
            }
        }
        false
    }
}
