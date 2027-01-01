//! How the reader takes the content of a pair (C2-W-069), asked on a sketch of its spelling: what the writer cannot
//! escape stands there as written, all else is neutral.
use super::{Arr, NodeKind, V, ch, children, code_span, grammar, kind, text};
use crate::write::node::{list, s};

/// How the sketch writes a text in a ruby or a fallback, which the writer leaves bare at first.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BareText {
    AsWritten,
    /// A mark before a brace there can still take a backslash.
    Neutral,
}

/// Whether the reader keeps a braced pair around `nodes` whole.
pub(super) fn braces_hold(w: &mut super::Writer<'_>, nodes: Arr<'_>, mark: char) -> bool {
    holds_in_braces(&content_sketch(w, nodes, BareText::AsWritten), mark)
}

/// Whether braces keep a pair around `nodes` at least as whole as bare marks do. A raw mark before a brace ends the
/// braced form early, and C2-I-057 reads a run of marks there as text in the bare form alone.
pub(super) fn braces_hold_no_less(w: &mut super::Writer<'_>, nodes: Arr<'_>, mark: char) -> bool {
    let content = content_sketch(w, nodes, BareText::Neutral);
    holds_in_braces(&content, mark)
        || !crate::inline::is_one_pair(&format!("{mark}{content}{mark}"))
}

fn holds_in_braces(content: &str, mark: char) -> bool {
    !content.contains(mark) || crate::inline::is_one_pair(&format!("{{{mark}{content}{mark}}}"))
}

fn content_sketch(w: &mut super::Writer<'_>, nodes: Arr<'_>, bare: BareText) -> String {
    let mut sketch = Sketch {
        out: String::new(),
        pending: Vec::new(),
        bare,
    };
    sketch.queue(nodes.iter(), false);
    while let Some(step) = sketch.pending.pop() {
        match step {
            Step::Node(node, is_bare) => sketch.add(w, node, is_bare),
            Step::Mark(mark) => sketch.out.push_str(mark),
        }
    }
    sketch.out
}

enum Step<'t> {
    /// A node, and whether it is part of a ruby or a fallback.
    Node(V<'t>, bool),
    Mark(&'static str),
}

struct Sketch<'t> {
    out: String,
    /// What is left to add, the next step last.
    pending: Vec<Step<'t>>,
    bare: BareText,
}

impl<'t> Sketch<'t> {
    fn queue(&mut self, nodes: impl DoubleEndedIterator<Item = V<'t>>, is_bare: bool) {
        let steps = nodes.rev().map(|node| Step::Node(node, is_bare));
        self.pending.extend(steps);
    }

    fn add(&mut self, w: &mut super::Writer<'_>, node: V<'t>, is_bare: bool) {
        match kind(node) {
            NodeKind::Text if is_bare && self.bare == BareText::AsWritten => {
                self.out.push_str(text(node));
            }
            NodeKind::Text => self.add_neutral(text(node)),
            NodeKind::SoftBreak => self.out.push('\n'),
            NodeKind::HardBreak => self.out.push_str("\\\n"),
            NodeKind::NonBreakingSpace => self.out.push_str("\\ "),
            // A backtick of the span can end a span that a raw value opens.
            NodeKind::Code | NodeKind::Math | NodeKind::RawInline | NodeKind::LiteralInline => {
                let value = s(node, "value").unwrap_or_default();
                self.out.push_str(&code_span(value));
            }
            NodeKind::CitationGroup => {
                let raw = super::edges::raw_text(node).unwrap_or(".");
                self.out.push_str(raw);
            }
            NodeKind::SmallCaps => self.queue(children(node).iter(), is_bare),
            NodeKind::Ruby => self.queue_ruby(node),
            NodeKind::InlineExtension => match super::edges::written_fallback(w, node) {
                Some(fallback) => self.queue(fallback.iter(), true),
                None => self.out.push('.'),
            },
            _ => self.add_other(node, is_bare),
        }
    }

    /// C2-A-175: each annotation stands in parentheses behind its base.
    fn queue_ruby(&mut self, ruby: V<'t>) {
        let pairs = list(ruby, "pairs").unwrap_or_else(Arr::empty);
        for pair in pairs.iter().rev() {
            let part = |name| list(pair, name).unwrap_or_else(Arr::empty);
            self.pending.push(Step::Mark(")"));
            self.queue(part("annotation").iter(), true);
            self.pending.push(Step::Mark("("));
            self.queue(part("base").iter(), true);
        }
    }

    fn add_other(&mut self, node: V<'t>, is_bare: bool) {
        if kind(node) == NodeKind::Comment {
            let value = s(node, "value").unwrap_or_default();
            let (open, close) = if super::edges::braced_comment(node) {
                ("{% ", " %}")
            } else {
                (" %% ", "")
            };
            self.out.extend([open, value, close]);
        } else if super::edges::empty_wrapper(node) {
            // It writes nothing.
        } else if grammar::bracket_barrier(kind(node)) || children(node).is_empty() {
            self.out.push('.');
        } else {
            self.out.push_str("{^");
            self.pending.push(Step::Mark("^}"));
            self.queue(children(node).iter(), is_bare);
        }
    }

    /// A text that the read-back check can escape: it opens no form, but a backtick in it can end a code span.
    fn add_neutral(&mut self, value: &str) {
        for c in value.chars() {
            match c {
                ch::TICK => self.out.push_str("\\`"),
                ch::RBRACE => self.out.push(c),
                c if c.is_ascii_punctuation() => self.out.push('.'),
                c => self.out.push(c),
            }
        }
    }
}
