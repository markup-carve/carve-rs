//! How the reader takes the content of a pair (C2-W-069), asked on a sketch of its spelling: what the writer cannot
//! escape stands there as written, all else is neutral.
use super::{Arr, NodeKind, V, ch, children, code_span, grammar, kind, text};
use crate::inline::leading_pair_is_whole;
use crate::write::node::{list, s};

/// Whether no mark below `nodes` ends the braced form of a pair around them early.
pub(super) fn braces_hold(w: &mut super::Writer<'_>, nodes: Arr<'_>, mark: char) -> bool {
    // The writer leaves the mark bare in a ruby or a fallback.
    let content = content_sketch(w, nodes, Some(mark));
    !content.contains(&format!("{mark}}}")) || in_braces(&content, mark) != Some(false)
}

/// Whether braces keep a pair around `nodes` at least as whole as bare marks do. A raw mark before a brace ends the
/// braced form early, and C2-I-057 reads a run of marks there as text in the bare form alone.
pub(super) fn braces_hold_no_less(w: &mut super::Writer<'_>, nodes: Arr<'_>, mark: char) -> bool {
    // A mark before a brace in a ruby or a fallback can still take a backslash.
    let content = content_sketch(w, nodes, None);
    !content.contains(mark)
        || in_braces(&content, mark) == Some(true)
        || leading_pair_is_whole(&format!("{mark}{content}{mark}")) != Some(true)
}

fn in_braces(content: &str, mark: char) -> Option<bool> {
    leading_pair_is_whole(&format!("{{{mark}{content}{mark}}}"))
}

fn content_sketch(w: &mut super::Writer<'_>, nodes: Arr<'_>, live: Option<char>) -> String {
    let mut sketch = Sketch {
        out: String::new(),
        pending: Vec::new(),
        live,
        has_raw_backtick: false,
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
    /// The mark that stays as it is in the text of a ruby or a fallback.
    live: Option<char>,
    /// Whether a raw value can have opened a code span.
    has_raw_backtick: bool,
}

impl<'t> Sketch<'t> {
    fn queue(&mut self, nodes: impl DoubleEndedIterator<Item = V<'t>>, is_bare: bool) {
        let steps = nodes.rev().map(|node| Step::Node(node, is_bare));
        self.pending.extend(steps);
    }

    fn add(&mut self, w: &mut super::Writer<'_>, node: V<'t>, is_bare: bool) {
        match kind(node) {
            NodeKind::Text => match self.live.filter(|_| is_bare) {
                Some(mark) => self.add_live_text(text(node), mark),
                None => self.add_text(text(node)),
            },
            NodeKind::SoftBreak => self.out.push('\n'),
            NodeKind::HardBreak => self.out.push_str("\\\n"),
            NodeKind::NonBreakingSpace => self.out.push_str("\\ "),
            NodeKind::Code | NodeKind::Math | NodeKind::RawInline | NodeKind::LiteralInline
                if self.has_raw_backtick =>
            {
                let value = s(node, "value").unwrap_or_default();
                self.out.push_str(&code_span(value));
            }
            NodeKind::CitationGroup => {
                self.add_raw(super::edges::raw_text(node).unwrap_or("."));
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
            self.out.push_str(open);
            self.add_raw(value);
            self.out.push_str(close);
        } else if super::edges::empty_wrapper(node) {
            // It writes nothing.
        } else if children(node).is_empty() {
            self.out.push('.');
        } else {
            let (open, close) = if grammar::bracket_barrier(kind(node)) {
                ("[", "](u)")
            } else {
                ("{^", "^}")
            };
            self.out.push_str(open);
            self.pending.push(Step::Mark(close));
            self.queue(children(node).iter(), is_bare);
        }
    }

    fn add_raw(&mut self, value: &str) {
        self.has_raw_backtick |= value.contains(ch::TICK);
        self.out.push_str(value);
    }

    /// A text that the read-back check can escape: it opens no form, but a backtick in it can end a code span.
    fn add_text(&mut self, value: &str) {
        for c in value.chars() {
            match c {
                ch::TICK => self.out.push_str("\\`"),
                ch::RBRACE => self.out.push(c),
                c if c.is_ascii_punctuation() => self.out.push('.'),
                c => self.out.push(c),
            }
        }
    }

    /// A text whose marks stay live, besides those behind a backslash or in a code span of the text. Nothing of it joins
    /// with a neighbor, as the writer escapes what would.
    fn add_live_text(&mut self, value: &str, mark: char) {
        let mut at = 0;
        while let Some(c) = value.get(at..).and_then(|rest| rest.chars().next()) {
            let behind = match c {
                '\\' => {
                    let next = value.get(at + 1..).and_then(|rest| rest.chars().next());
                    at + 1 + next.map_or(0, char::len_utf8)
                }
                ch::TICK => super::edges::code_behind(value, at),
                _ => at + c.len_utf8(),
            };
            match c {
                '\\' | ch::TICK => self.out.push('.'),
                c if c == mark => self.out.push(c),
                c => self.add_text(c.encode_utf8(&mut [0; 4])),
            }
            at = behind;
        }
    }
}
