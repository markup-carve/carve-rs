//! C2-W-117: values that a line comment changes where the read-back comparison does not reach them,
//! because a flattened wrapper or raw text before them leaves the tree and the parse without a common place.

use super::node::{children, has, id, s, text};
use super::state::{Writer, lose, lose_at};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::V;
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
    let mut scan = Scan {
        lost_nodes,
        comment: None,
    };
    let mut pending = vec![Step::Enter(root)];
    while let Some(step) = pending.pop() {
        match step {
            Step::Enter(node) => {
                scan.enter(w, node);
                let from = pending.len();
                scan.push_content(node, &mut pending);
                pending.get_mut(from..).unwrap_or_default().reverse();
            }
            Step::Close(node) => scan.close(node),
        }
    }
}

enum Step<'t> {
    Enter(V<'t>),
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
}

impl<'t> Scan<'t> {
    fn is_lost(&self, node: V<'t>) -> bool {
        self.lost_nodes.contains(&id(node))
    }

    /// C2-A-175, C2-X-023: whether `node` is written as its content alone.
    fn is_transparent(&self, node: V<'t>) -> bool {
        matches!(kind(node), NodeKind::SmallCaps | NodeKind::InlineExtension) && self.is_lost(node)
    }

    /// C2-W-124: below a node that does not read back only the node is reported, unless it is written as its content.
    fn push_content(&self, node: V<'t>, pending: &mut Vec<Step<'t>>) {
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
            pending.extend(written.map(Step::Enter));
            if !transparent {
                pending.push(Step::Close(node));
            }
        });
    }

    fn enter(&mut self, w: &mut Writer<'_>, node: V<'t>) {
        match kind(node) {
            NodeKind::SoftBreak | NodeKind::HardBreak => self.comment = None,
            NodeKind::Text => {
                let value = text(node);
                if self.comment.is_some()
                    && let Some(at) = value.find('\n')
                {
                    lose_at(w, node, Some("value"), Some(at));
                }
                self.pass(w, value);
            }
            NodeKind::CitationGroup => {
                let raw = s(node, "raw").unwrap_or("");
                self.pass(w, raw);
                let last_line = raw.rsplit('\n').next().unwrap_or(raw);
                if !crate::inline::line_comment_openers(last_line).is_empty() {
                    self.comment = Some(Comment::Other);
                }
            }
            NodeKind::Comment if s(node, "form") == Some("line") => {
                self.continue_comment(w);
                self.comment = Some(Comment::Node(node));
            }
            _ if self.is_transparent(node) || writes_nothing(node) => {}
            _ => self.continue_comment(w),
        }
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
    super::grammar::delimiter(kind(node)).is_some() && children(node).is_empty()
}
