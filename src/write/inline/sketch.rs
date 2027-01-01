//! How the reader takes the content of a pair (C2-W-069), asked on a sketch of its spelling: what the writer cannot
//! escape stands there as written, all else is neutral.
use super::{Arr, NodeKind, V, ch, children, kind, text};
use crate::inline::leading_pair_is_whole;
use crate::write::node::{list, s};
use std::borrow::Cow;
use std::collections::HashSet;

mod atoms;

/// The text whose mark can pair with the pair around it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PairingText {
    /// A direct child, whose mark takes a backslash in the bare form alone.
    Direct,
    /// A text of a ruby, a fallback or a raw value, where the writer leaves the mark bare.
    Bare,
}

/// Whether a pair around `nodes` takes braces. `braces` is the form that the scan of its texts chose. It gives way only
/// to a form that the reader holds whole, as the repairs can still change what the sketch shows. Where the reader holds
/// both, braces win if they save a backslash.
pub(super) fn settled_braces(
    w: &mut super::Writer<'_>,
    nodes: Arr<'_>,
    (mark, pairing): (char, PairingText),
    braces: bool,
) -> bool {
    let braces_win = !braces && pairing == PairingText::Direct;
    let mut is_other_certain = |repairs| {
        let Some(content) = content_sketch(w, nodes, (mark, pairing), repairs) else {
            return false;
        };
        // Without such a mark both forms hold the content.
        content.contains(mark)
            && is_whole(&content, mark, !braces)
            && (braces_win || !is_whole(&content, mark, braces))
    };
    let gives_way = is_other_certain(Repairs::Open) && is_other_certain(Repairs::Done);
    braces != gives_way
}

/// Whether the reader holds all of `content` in one pair.
fn is_whole(content: &str, mark: char, braces: bool) -> bool {
    let pair = if braces {
        format!("{{{mark}{content}{mark}}}")
    } else {
        format!("{mark}{content}{mark}")
    };
    leading_pair_is_whole(&pair) == Some(true)
}

/// Whether the repairs have escaped what they can: an opener of a raw value that holds no closer for it, and each
/// backtick of a text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Repairs {
    Open,
    Done,
}

/// `None` where the reader takes the tail of a link or an image for text.
fn content_sketch(
    w: &mut super::Writer<'_>,
    nodes: Arr<'_>,
    (mark, pairing): (char, PairingText),
    repairs: Repairs,
) -> Option<String> {
    let mut sketch = Sketch {
        out: String::new(),
        pending: Vec::new(),
        mark,
        is_live: pairing == PairingText::Bare,
        repairs,
        has_raw_backtick: false,
        end: End::Other,
    };
    sketch.queue(nodes.iter(), false);
    while let Some(step) = sketch.pending.pop() {
        match step {
            Step::Node(node, _) if !atoms::has_readable_tail(node) => return None,
            Step::Node(node, is_bare) => sketch.add(w, node, is_bare),
            Step::Close(spelling) => sketch.add_spelled(&spelling),
            Step::Code(spelling) => sketch.add_spelled(&spelling),
        }
    }
    Some(sketch.out)
}

enum Step<'t> {
    /// A node, and whether it is part of a ruby or a fallback.
    Node(V<'t>, bool),
    /// What stands behind the content of a node.
    Close(Cow<'static, str>),
    /// C2-W-112: code spans with nothing between them, which are written as one.
    Code(String),
}

/// What the sketch ends in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// Neutral characters for this many marks of a text.
    TextMarks(usize),
    /// A mark of a raw value.
    RawMark,
    Other,
}

struct Sketch<'t> {
    out: String,
    /// What is left to add, the next step last.
    pending: Vec<Step<'t>>,
    /// The mark of the pair.
    mark: char,
    /// Whether the mark stays as it is in the text of a ruby or a fallback.
    is_live: bool,
    repairs: Repairs,
    /// Whether a raw value can have opened a code span.
    has_raw_backtick: bool,
    end: End,
}

impl<'t> Sketch<'t> {
    fn queue(&mut self, nodes: impl Iterator<Item = V<'t>>, is_bare: bool) {
        let nodes: Vec<_> = nodes.collect();
        let first = self.pending.len();
        let mut at = 0;
        while let Some(&node) = nodes.get(at) {
            let mut end = at + 1;
            while super::joins_next_code(&nodes, end - 1) {
                end += 1;
            }
            self.pending.push(match nodes.get(at..end) {
                Some(run @ [_, _, ..]) => Step::Code(atoms::code_run(run)),
                _ => Step::Node(node, is_bare),
            });
            at = end;
        }
        if let Some(steps) = self.pending.get_mut(first..) {
            steps.reverse();
        }
    }

    fn add(&mut self, w: &mut super::Writer<'_>, node: V<'t>, is_bare: bool) {
        match kind(node) {
            NodeKind::Text => {
                if is_bare && (self.is_live || self.has_raw_backtick) {
                    self.add_bare_text(text(node));
                } else {
                    self.add_text(text(node));
                }
                if super::text_suffix(node) {
                    self.add_spelled(&super::plain_block(node));
                }
            }
            NodeKind::CitationGroup => self.add_raw(s(node, "raw").unwrap_or_default()),
            NodeKind::SmallCaps => self.queue(children(node).iter(), is_bare),
            NodeKind::Ruby => self.queue_ruby(node),
            NodeKind::InlineExtension => match super::edges::written_fallback(w, node) {
                Some(fallback) => self.queue(fallback.iter(), true),
                None => self.add_atom(node, is_bare),
            },
            NodeKind::Comment => self.add_comment(node),
            _ if super::edges::empty_wrapper(node) => {} // It writes nothing.
            _ => self.add_atom(node, is_bare),
        }
    }

    /// C2-A-175: each annotation stands in parentheses behind its base.
    fn queue_ruby(&mut self, ruby: V<'t>) {
        let pairs = list(ruby, "pairs").unwrap_or_else(Arr::empty);
        for pair in pairs.iter().rev() {
            let part = |name| list(pair, name).unwrap_or_else(Arr::empty);
            self.pending.push(Step::Close(")".into()));
            self.queue(part("annotation").iter(), true);
            self.pending.push(Step::Close("(".into()));
            self.queue(part("base").iter(), true);
        }
    }

    fn add_comment(&mut self, node: V<'t>) {
        let value = s(node, "value").unwrap_or_default();
        if super::edges::braced_comment(node) {
            self.add_spelled("{% ");
            self.add_raw(value);
            self.add_spelled(" %}");
        } else {
            self.add_spelled(" ");
            self.add_raw(&super::line_comment::spelled_line_comment(node, value));
        }
    }

    /// A node with delimiters of its own. They stand as written, since a raw value can open a form that they close.
    fn add_atom(&mut self, node: V<'t>, is_bare: bool) {
        match atoms::spelling(node) {
            atoms::Spelling::Whole(spelling) => self.add_spelled(&spelling),
            atoms::Spelling::Around(open, close) => {
                self.add_spelled(&open);
                self.pending.push(Step::Close(close));
                self.queue(children(node).iter(), is_bare);
            }
        }
    }

    fn add_spelled(&mut self, value: &str) {
        if !value.is_empty() {
            self.out.push_str(value);
            self.end = End::Other;
        }
    }

    fn add_raw(&mut self, value: &str) {
        if value.is_empty() {
            return;
        }
        // C2-I-057: the marks of a text before the value are part of its run.
        if let End::TextMarks(count) = self.end
            && value.starts_with(self.mark)
        {
            self.out.truncate(self.out.len() - count);
            self.out.extend(std::iter::repeat_n(self.mark, count));
        }
        self.has_raw_backtick |= value.contains(ch::TICK);
        if self.repairs == Repairs::Done {
            self.add_escaped_openers(value);
        } else {
            self.out.push_str(value);
        }
        self.end = if value.ends_with(self.mark) {
            End::RawMark
        } else {
            End::Other
        };
    }

    fn add_escaped_openers(&mut self, value: &str) {
        // From the end, so that one pass knows the closers behind each opener.
        let mut closers = HashSet::new();
        let mut openers = Vec::new();
        let (mut behind, mut second) = (None, None);
        let mut is_bracket_closed = false;
        for (at, c) in value.char_indices().rev() {
            match behind {
                _ if c == ch::RBRACKET => is_bracket_closed = true,
                _ if c == ch::LBRACKET => {
                    if !is_bracket_closed {
                        openers.push(at);
                    }
                }
                Some(ch::RBRACE) => {
                    closers.insert(c);
                }
                Some(mark) if c == ch::LBRACE && mark.is_ascii_punctuation() => {
                    // An id opens an attribute block, not a comment.
                    let is_id = mark == '#' && second.is_some_and(crate::chars::is_word);
                    if !is_id && !closers.contains(&mark) {
                        openers.push(at);
                    }
                }
                _ => {}
            }
            (behind, second) = (Some(c), behind);
        }
        let mut from = 0;
        for at in openers.into_iter().rev() {
            self.out.push_str(value.get(from..at).unwrap_or_default());
            self.out.push('\\');
            from = at;
        }
        self.out.push_str(value.get(from..).unwrap_or_default());
    }

    /// A text that the read-back check can escape: it opens no form, but a backtick in it can end a code span.
    fn add_text(&mut self, value: &str) {
        for c in value.chars() {
            self.add_neutral(c);
        }
    }

    fn add_neutral(&mut self, c: char) {
        let end = match self.end {
            End::RawMark if c == self.mark => {
                self.out.push(c);
                return;
            }
            End::TextMarks(count) if c == self.mark => End::TextMarks(count + 1),
            _ if c == self.mark => End::TextMarks(1),
            _ => End::Other,
        };
        match c {
            ch::TICK if self.has_raw_backtick && self.repairs == Repairs::Open => self.out.push(c),
            ch::TICK => self.out.push_str("\\`"),
            c if c.is_ascii_punctuation() && c != ch::RBRACE => self.out.push('.'),
            c => self.out.push(c),
        }
        self.end = end;
    }

    /// The text of a ruby or a fallback. Its marks stay live, besides those behind a backslash or in a code span of the
    /// text. Nothing of it joins with a neighbor, as the writer escapes what would, but its backticks can end a code
    /// span that a raw value opens.
    fn add_bare_text(&mut self, value: &str) {
        let mut at = 0;
        while let Some(c) = value.get(at..).and_then(|rest| rest.chars().next()) {
            let behind = match c {
                '\\' => {
                    let next = value.get(at + 1..).and_then(|rest| rest.chars().next());
                    at + 1 + next.map_or(0, char::len_utf8)
                }
                ch::TICK if !self.has_raw_backtick => super::edges::code_behind(value, at),
                _ => at + c.len_utf8(),
            };
            match c {
                ch::TICK if self.has_raw_backtick => self.add_spelled("`"),
                '\\' | ch::TICK => self.add_spelled("."),
                c if c == self.mark && self.is_live => {
                    self.out.push(c);
                    self.end = End::Other;
                }
                c => self.add_neutral(c),
            }
            at = behind;
        }
    }
}
