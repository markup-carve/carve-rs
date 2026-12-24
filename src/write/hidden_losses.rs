//! C2-W-117: values that a line comment or a line feed changes where the read-back comparison does not reach them,
//! because another loss before them leaves the tree and the parse without a common place.

use super::blocks::uses_hard_break_opener;
use super::node::{children, has, id, s, text};
use super::state::{Writer, lose, lose_at};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::{for_each_slot, kind};

/// Reports each line comment that takes the content behind it into its value, each text that such a comment takes
/// (C2-I-024), and each text that holds a line feed, which reads back as two nodes.
pub(super) fn report(w: &mut Writer<'_>, root: V<'_>) {
    if w.sp.losses.is_empty() {
        return;
    }
    let lost_nodes =
        w.sp.losses
            .iter()
            .filter(|loss| loss.code == "structure-unspellable")
            .filter_map(|loss| loss.node)
            .collect();
    let mut scan = Scan {
        lost_nodes,
        comment: None,
        blanks: Vec::new(),
        tail: String::new(),
    };
    let mut pending = vec![Step::Enter(root, Line::default())];
    while let Some(step) = pending.pop() {
        match step {
            Step::Enter(node, line) => {
                scan.enter(w, node, line);
                let from = pending.len();
                let of_block = kind(node) == NodeKind::Line;
                let line = Line {
                    bare_breaks: line.bare_breaks
                        || of_block
                        || (kind(node) == NodeKind::Div && uses_hard_break_opener(w, node)),
                    of_block: line.of_block || of_block,
                };
                scan.push_content(node, line, &mut pending);
                pending.get_mut(from..).unwrap_or_default().reverse();
            }
            Step::Close(node) => scan.close(w, node),
        }
    }
}

/// The source line that a node stands on.
#[derive(Clone, Copy, Default)]
struct Line {
    /// A hard break is written as a line feed alone.
    bare_breaks: bool,
    /// C2-B-135: a line of a line block, where percent signs are text.
    of_block: bool,
}

enum Step<'t> {
    Enter(V<'t>, Line),
    /// The writer ends the content of the node, with a mark of its own or with the line.
    Close(V<'t>),
}

/// A comment that is open at the current place of the line.
enum Comment<'t> {
    /// The comment node that the next written character changes.
    Node(V<'t>),
    /// A comment that already took content, or one that raw text opened.
    Other,
}

struct Scan<'t> {
    lost_nodes: AddrSet<usize>,
    comment: Option<Comment<'t>>,
    /// Blank texts in the comment, which it takes only with content behind them (C2-I-002).
    blanks: Vec<V<'t>>,
    /// The end of the written text before this place, where the marks of a comment can be split.
    tail: String,
}

impl<'t> Scan<'t> {
    fn is_lost(&self, node: V<'t>) -> bool {
        self.lost_nodes.contains(&id(node))
    }

    /// C2-A-175, C2-X-023: whether `node` is written as its content alone.
    fn is_transparent(&self, node: V<'t>) -> bool {
        matches!(kind(node), NodeKind::SmallCaps | NodeKind::InlineExtension) && self.is_lost(node)
    }

    /// C2-X-023: whether `node` is written as its source form, which holds none of its slots.
    fn is_source(&self, node: V<'t>) -> bool {
        kind(node) == NodeKind::InlineExtension && has(node, "source") && !self.is_lost(node)
    }

    /// C2-W-124: below a node that does not read back only the node is reported, unless it is written as its content or
    /// a comment takes it in.
    fn push_content(&self, node: V<'t>, line: Line, pending: &mut Vec<Step<'t>>) {
        let transparent = self.is_transparent(node);
        let stands_for_content =
            !transparent && kind(node) != NodeKind::Ruby && self.comment.is_none();
        let unwritten = writes_nothing(node) || (self.is_lost(node) && stands_for_content);
        if self.is_source(node) || unwritten {
            return;
        }
        let falls_back = transparent && has(node, "fallback");
        for_each_slot(node, false, &mut |nodes, path, _| {
            if path.starts_with("fallback") != falls_back || !is_written_slot(node, path) {
                return;
            }
            // A comment of its own block takes nothing from the block behind it.
            let blocks = holds_blocks(node) && (path == "children" || path.starts_with("fallback"));
            let written = nodes
                .iter()
                .filter(|child| !blocks || kind(*child) != NodeKind::Comment);
            pending.extend(written.map(|child| Step::Enter(child, line)));
            if !transparent {
                pending.push(Step::Close(node));
            }
        });
    }

    fn enter(&mut self, w: &mut Writer<'_>, node: V<'t>, line: Line) {
        let before = std::mem::take(&mut self.tail);
        match kind(node) {
            NodeKind::SoftBreak => self.end_line(),
            NodeKind::HardBreak => {
                if !line.bare_breaks {
                    self.continue_comment(w);
                }
                self.end_line();
            }
            NodeKind::Text => {
                self.text(w, node);
                self.tail = tail(&before, text(node));
            }
            NodeKind::CitationGroup => self.raw(w, s(node, "raw").unwrap_or(""), &before),
            NodeKind::Comment if s(node, "form") == Some("line") && !line.of_block => {
                if self.comment.is_some() {
                    self.continue_comment(w);
                    // The open comment holds the marks of this one, so the node is gone.
                    lose(w, node, None);
                } else {
                    self.comment = Some(Comment::Node(node));
                }
            }
            _ if self.is_transparent(node) || writes_nothing(node) => {}
            _ => self.continue_comment(w),
        }
    }

    fn text(&mut self, w: &mut Writer<'_>, node: V<'t>) {
        let value = text(node);
        let in_comment = self.comment.is_some();
        if let Some(at) = value.find('\n') {
            lose_at(w, node, Some("value"), Some(at));
        } else if in_comment && crate::chars::is_blank_line(value) {
            self.blanks.push(node);
            return;
        }
        self.pass(w, value);
        if in_comment {
            lose_at(w, node, Some("value"), Some(0));
        }
    }

    /// C2-I-023: raw text can open a comment, also with a percent sign at the end of the text before it.
    fn raw(&mut self, w: &mut Writer<'_>, raw: &str, before: &str) {
        self.pass(w, raw);
        let last_line = raw.rsplit('\n').next().unwrap_or(raw);
        let opens = |line: &str| !crate::inline::line_comment_openers(line).is_empty();
        let split = raw.starts_with('%') && last_line.len() == raw.len();
        if opens(last_line) || (split && opens(&format!("{before}{raw}"))) {
            self.comment = Some(Comment::Other);
        }
        self.tail = tail(before, raw);
    }

    /// A comment takes the closer of a span too, and what follows it. The marks of a ruby are part of its loss.
    fn close(&mut self, w: &mut Writer<'_>, node: V<'t>) {
        let k = kind(node);
        if super::grammar::delimiter(k).is_some() || super::grammar::bracket_barrier(k) {
            self.continue_comment(w);
        } else if k == NodeKind::Ruby {
            self.comment = self.comment.take().map(|_| Comment::Other);
        } else {
            self.comment = None;
        }
    }

    /// The written text `value` follows. Blanks before a line end change no comment (C2-I-002).
    fn pass(&mut self, w: &mut Writer<'_>, value: &str) {
        let line = value.split('\n').next().unwrap_or(value);
        if !crate::chars::is_blank_line(line) {
            self.continue_comment(w);
        }
        if line.len() < value.len() {
            self.end_line();
        }
    }

    fn end_line(&mut self) {
        self.comment = None;
        self.blanks.clear();
    }

    fn continue_comment(&mut self, w: &mut Writer<'_>) {
        for blank in std::mem::take(&mut self.blanks) {
            lose_at(w, blank, Some("value"), Some(0));
        }
        if let Some(Comment::Node(comment)) = self.comment {
            lose(w, comment, Some("value"));
            self.comment = Some(Comment::Other);
        }
    }
}

/// The slots with no place in the source, and the content of an include, which its target holds.
fn is_written_slot(node: V<'_>, path: &str) -> bool {
    let unwritten = path.starts_with("metadata") || path == "longDescription" || path == "short";
    !unwritten
        && match kind(node) {
            NodeKind::CitationGroup => false,
            NodeKind::CodeBlock => path != "title",
            NodeKind::Include => path == "caption",
            _ => true,
        }
}

fn holds_blocks(node: V<'_>) -> bool {
    !super::node::is_inline_parent(node)
        && !matches!(kind(node), NodeKind::Ruby | NodeKind::RubyPair)
}

fn writes_nothing(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Ruby => super::node::list(node, "pairs").is_none_or(Arr::is_empty),
        kind => super::grammar::delimiter(kind).is_some() && children(node).is_empty(),
    }
}

/// The last characters of `before` and `value` on the line, enough for a blank and a percent sign.
fn tail(before: &str, value: &str) -> String {
    let line_end = |c: &char| *c != '\n';
    let last = value.chars().rev().chain(before.chars().rev());
    let kept: Vec<char> = last.take(3).take_while(line_end).collect();
    kept.into_iter().rev().collect()
}
