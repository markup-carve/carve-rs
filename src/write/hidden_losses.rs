//! C2-W-117: values that a line comment changes where the read-back comparison does not reach them,
//! because a flattened wrapper or raw text before them leaves the tree and the parse without a common place.

use super::blocks::uses_hard_break_opener;
use super::node::{children, has, id, s, text};
use super::state::{Writer, lose, lose_at};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::{for_each_slot, kind};

/// C2-I-024: reports each line comment that takes the content behind it into its value, and each
/// text that continues behind the line feed ending such a comment.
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
    // C2-X-023: a source form that does not read back in its place still holds nothing of the fallback.
    let sources = w.inline_sources.iter().filter(|(_, source)| **source);
    let sources = sources.map(|(node, _)| *node).collect();
    let mut scan = Scan {
        lost_nodes,
        sources,
        comment: None,
        tail: String::new(),
    };
    let mut pending = vec![Step::Enter(root, false)];
    while let Some(step) = pending.pop() {
        match step {
            Step::Enter(node, bare_breaks) => {
                scan.enter(w, node, bare_breaks);
                let from = pending.len();
                let bare_breaks = bare_breaks
                    || kind(node) == NodeKind::Line
                    || (kind(node) == NodeKind::Div && uses_hard_break_opener(w, node));
                scan.push_content(node, bare_breaks, &mut pending);
                pending.get_mut(from..).unwrap_or_default().reverse();
            }
            Step::Close(node) => scan.close(node),
        }
    }
}

enum Step<'t> {
    /// The node, and whether a hard break in it is written as a line feed alone.
    Enter(V<'t>, bool),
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
    /// The extensions that were written as their source form.
    sources: AddrSet<usize>,
    comment: Option<Comment<'t>>,
    /// The end of the written text before this place, where the marks of a comment can be split.
    tail: String,
}

impl<'t> Scan<'t> {
    fn is_lost(&self, node: V<'t>) -> bool {
        self.lost_nodes.contains(&id(node))
    }

    /// C2-A-175, C2-X-023: whether `node` is written as its content alone.
    fn is_transparent(&self, node: V<'t>) -> bool {
        matches!(kind(node), NodeKind::SmallCaps | NodeKind::InlineExtension)
            && self.is_lost(node)
            && !self.sources.contains(&id(node))
    }

    /// C2-W-124: below a node that does not read back only the node is reported, unless it is written as its content.
    fn push_content(&self, node: V<'t>, bare_breaks: bool, pending: &mut Vec<Step<'t>>) {
        let transparent = self.is_transparent(node);
        if self.is_lost(node) && !transparent && kind(node) != NodeKind::Ruby {
            return;
        }
        let falls_back = transparent && has(node, "fallback");
        for_each_slot(node, false, &mut |nodes, path, _| {
            if path.starts_with("fallback") != falls_back {
                return;
            }
            // A comment of its own block takes nothing from the block behind it.
            let blocks = holds_blocks(node) && (path == "children" || path.starts_with("fallback"));
            let written = nodes
                .iter()
                .filter(|child| !blocks || kind(*child) != NodeKind::Comment);
            pending.extend(written.map(|child| Step::Enter(child, bare_breaks)));
            if !transparent {
                pending.push(Step::Close(node));
            }
        });
    }

    fn enter(&mut self, w: &mut Writer<'_>, node: V<'t>, bare_breaks: bool) {
        let before = std::mem::take(&mut self.tail);
        match kind(node) {
            NodeKind::SoftBreak => self.comment = None,
            NodeKind::HardBreak => {
                if !bare_breaks {
                    self.continue_comment(w);
                }
                self.comment = None;
            }
            NodeKind::Text => {
                let value = text(node);
                if self.comment.is_some()
                    && let Some(at) = value.find('\n')
                {
                    lose_at(w, node, Some("value"), Some(at));
                }
                self.pass(w, value);
                self.tail = tail(&before, value);
            }
            NodeKind::CitationGroup => self.raw(w, s(node, "raw").unwrap_or(""), &before),
            NodeKind::Comment if s(node, "form") == Some("line") => {
                self.continue_comment(w);
                self.comment = Some(Comment::Node(node));
            }
            _ if self.is_transparent(node) || writes_nothing(node) => {}
            _ => self.continue_comment(w),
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

    /// A comment that took content takes the closer of a span too. One at the end of a span ends its line there,
    /// and the marks of a ruby are part of the loss of the ruby.
    fn close(&mut self, node: V<'t>) {
        let k = kind(node);
        let span = super::grammar::delimiter(k).is_some() || super::grammar::bracket_barrier(k);
        self.comment = match self.comment.take() {
            Some(Comment::Node(_)) if k == NodeKind::Ruby => Some(Comment::Other),
            Some(Comment::Other) if span || k == NodeKind::Ruby => Some(Comment::Other),
            _ => None,
        };
    }

    /// The written text `value` follows. Blanks before a line end change no comment (C2-I-002).
    fn pass(&mut self, w: &mut Writer<'_>, value: &str) {
        let line = value.split('\n').next().unwrap_or(value);
        if !crate::chars::is_blank_line(line) {
            self.continue_comment(w);
        }
        if line.len() < value.len() {
            self.comment = None;
        }
    }

    fn continue_comment(&mut self, w: &mut Writer<'_>) {
        if let Some(Comment::Node(comment)) = self.comment {
            lose(w, comment, Some("value"));
            self.comment = Some(Comment::Other);
        }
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
