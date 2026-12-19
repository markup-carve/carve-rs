//! C2-W-088, C2-W-125 case six: the backtick kind of a block whose glued backtick lengthens a code span.

use super::inline::code_span;
use super::node::{N, children, has, is_break, s, text};
use super::state::Writer;
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::write::grammar::{byte, ch};
use crate::write::node::kind;

/// The bare spelling of a block's inline content, as the backtick runs of the parse see it.
#[derive(Default)]
struct Bare<'t> {
    text: Vec<u8>,
    /// Whether each byte of `text` is a byte of a text node.
    from_text: Vec<bool>,
    leaves: Vec<N<'t>>,
    /// The code-like spans the tree holds, as byte ranges of `text`.
    spans: Vec<(usize, usize)>,
    glued: bool,
    glued_before: bool,
    glued_before_leaves: AddrSet<usize>,
}

impl<'t> Bare<'t> {
    fn new(nodes: &[N<'t>]) -> Self {
        let mut bare = Self::default();
        bare.flatten(nodes.iter().copied());
        bare
    }

    fn flatten(&mut self, nodes: impl Iterator<Item = N<'t>> + Clone) {
        let mut before: Option<N<'t>> = None;
        let mut rest = nodes.clone().skip(1);
        for node in nodes {
            let next = rest.next();
            if kind(node) == NodeKind::Text {
                self.add_text(node, before);
                if text(node).ends_with(ch::TICK)
                    && next.is_some_and(|n| matches!(kind(n), NodeKind::Code | NodeKind::RawInline))
                {
                    self.glued = true;
                    self.glued_before = true;
                    self.glued_before_leaves.insert(super::node::id(node));
                }
            } else if let Some(value) = code_like(node) {
                let spelled = code_span(value);
                let start = self.text.len();
                self.spans.push((start, start + spelled.len()));
                self.add(spelled.as_bytes(), false);
                if kind(node) == NodeKind::RawInline {
                    self.add(b"\x01", false);
                }
            } else if is_break(Some(node)) {
                self.add(b"\n", false);
            } else {
                self.add(b"\x01", false);
                self.flatten(children(node).iter());
                self.add(b"\x01", false);
            }
            before = Some(node);
        }
    }

    fn add_text(&mut self, node: N<'t>, before: Option<N<'t>>) {
        if text(node).starts_with(ch::TICK)
            && before.is_some_and(|b| {
                matches!(
                    kind(b),
                    NodeKind::Code | NodeKind::LiteralInline | NodeKind::Math
                ) && !has(b, "attrs")
            })
        {
            self.glued = true;
        }
        self.leaves.push(node);
        self.add(text(node).as_bytes(), true);
    }

    fn add(&mut self, bytes: &[u8], from_text: bool) {
        self.text.extend_from_slice(bytes);
        self.from_text
            .extend(std::iter::repeat_n(from_text, bytes.len()));
    }

    fn is_text(&self, at: usize) -> bool {
        self.from_text.get(at).copied().unwrap_or(false)
    }

    /// The code spans that the bare text forms by its backtick runs (C2-I-015).
    fn spans_found(&self) -> Vec<(usize, usize)> {
        let b = &self.text;
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut at = 0;
        while at < b.len() {
            if b.get(at) != Some(&byte::TICK) {
                at += 1;
                continue;
            }
            let start = at;
            while b.get(at + 1) == Some(&byte::TICK) {
                at += 1;
            }
            let escaped = start > 0
                && self.is_text(start)
                && self.is_text(start - 1)
                && b.get(start - 1) == Some(&b'\\');
            runs.push((if escaped { start + 1 } else { start }, at + 1));
            at += 1;
        }
        // The next run of the same length behind each run, so the pairing reads the runs once.
        let mut next = vec![None; runs.len()];
        let mut nearest = std::collections::HashMap::new();
        for (at, &(start, end)) in runs.iter().enumerate().rev() {
            if let Some(slot) = next.get_mut(at) {
                *slot = nearest.get(&(end - start)).copied();
            }
            nearest.insert(end - start, at);
        }
        let mut spans = Vec::new();
        let mut open = 0;
        while let Some(&(start, end)) = runs.get(open) {
            let close = next.get(open).copied().flatten();
            if let Some(close) = close.filter(|_| start != end)
                && let Some(&(_, close_end)) = runs.get(close)
            {
                spans.push((start, close_end));
                open = close;
            }
            open += 1;
        }
        spans
    }
}

/// Whether a text backtick touches a code-like sibling anywhere below `nodes`, the only case `Bare` can mark glued.
fn glued_anywhere<'t>(nodes: impl Iterator<Item = N<'t>> + Clone) -> bool {
    let mut before: Option<N<'t>> = None;
    for node in nodes {
        if kind(node) == NodeKind::Text {
            let value = text(node);
            if value.starts_with(ch::TICK) && before.is_some_and(|b| code_like(b).is_some()) {
                return true;
            }
        } else if code_like(node).is_some() {
            if before.is_some_and(|b| kind(b) == NodeKind::Text && text(b).ends_with(ch::TICK)) {
                return true;
            }
        } else if glued_anywhere(children(node).iter()) {
            return true;
        }
        before = Some(node);
    }
    false
}

fn code_like(node: N<'_>) -> Option<&str> {
    matches!(
        kind(node),
        NodeKind::Code | NodeKind::LiteralInline | NodeKind::Math | NodeKind::RawInline
    )
    .then(|| s(node, "value"))
    .flatten()
}

/// C2-W-088, C2-W-125 case six: a backtick of text glued behind a code span lengthens its closing run. Where the bare
/// text then pairs the backtick runs of the block otherwise than the tree, its parse holds a code span the tree does
/// not, which reports the backtick kind, so every backtick that starts a run in the text of the block takes a
/// backslash, not only the glued one.
pub fn escape_backtick_kind<'t>(w: &mut Writer<'t>, nodes: &[N<'t>]) {
    if !w.kind_escapes || !glued_anywhere(nodes.iter().copied()) {
        return;
    }
    let bare = Bare::new(nodes);
    if !bare.glued {
        return;
    }
    let found = bare.spans_found();
    if !bare.glued_before && found.iter().all(|span| bare.spans.contains(span)) {
        return;
    }
    // A span that starts in text reports the backtick kind. A span that starts on the node's own mark asks only for
    // the glued-prefix repair of C2-W-125, so later unpaired text runs stay bare.
    let text_opener = found.iter().any(|&(start, _)| bare.is_text(start));
    for &node in &bare.leaves {
        let glued_leaf = bare.glued_before_leaves.contains(&super::node::id(node));
        if bare.glued_before && !text_opener && !glued_leaf {
            continue;
        }
        escape_backticks_in_leaf(w, node, glued_leaf);
    }
}

/// Escapes the first backtick of each run of a text, and every backtick of a run glued before a code span.
fn escape_backticks_in_leaf<'t>(w: &mut Writer<'t>, node: N<'t>, glued_leaf: bool) {
    let value = text(node).as_bytes();
    let glued_run_start = if glued_leaf {
        value.len() - value.iter().rev().take_while(|&&b| b == byte::TICK).count()
    } else {
        value.len()
    };
    for (at, &b) in value.iter().enumerate() {
        if b == byte::TICK
            && (at >= glued_run_start || at == 0 || value.get(at - 1) != Some(&byte::TICK))
            && !w.escapes_of(node).contains(&at)
        {
            w.add_escape(node, at);
        }
    }
}
