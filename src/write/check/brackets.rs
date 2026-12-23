//! Caret links, dropped trials, bracket and backtick runs, and escape chains.

use super::super::node::{N, children, id, s, text};
use super::super::state::Writer;
use super::{Built, Check, escape_at};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;
use std::collections::HashSet;

/// Whether a link below `doc` has text that starts with a caret.
#[cfg(test)]
pub fn holds_caret_link(doc: V<'_>) -> bool {
    // An arena tree is walked through its typed slots: the generic slot walk costs a share of every `fmt`.
    let typed = match doc {
        V::Doc(d) => typed_caret_links(d.children.iter()),
        V::Node(n) => typed_caret_link(n),
        _ => None,
    };
    if let Some(found) = typed {
        return found;
    }
    let mut nodes = Vec::new();
    super::super::node::descendants(doc, &mut nodes);
    nodes
        .into_iter()
        .any(|n| kind(n) == NodeKind::Link && super::super::inline::leading_caret(n))
}

/// [`super::super::inline::leading_caret`] of every link below `n`, on the typed tree; `None` where no caret link was
/// found and a JSON slot (a citation locator, extension slots) holds nodes the typed children do not reach.
#[cfg(test)]
pub(super) fn typed_caret_link(n: &crate::ast::Node<'_>) -> Option<bool> {
    use crate::ast::Node;
    match n {
        Node::Link(l) if caret_text(l.children) => return Some(true),
        Node::Text(_) => return Some(false),
        _ => {}
    }
    let (mut found, mut json) = (false, false);
    n.for_each_child(&mut |c| {
        if !found {
            match typed_caret_link(c) {
                Some(true) => found = true,
                None => json = true,
                Some(false) => {}
            }
        }
    });
    if found {
        return Some(true);
    }
    json |= matches!(n, Node::Citation(c) if c.locator.is_some())
        || matches!(n, Node::BlockExtension(e) if e.slots.is_some())
        || matches!(n, Node::InlineExtension(e) if e.slots.is_some());
    (!json).then_some(false)
}

/// [`super::super::inline::leading_caret`] of a link holding `kids`.
#[cfg(test)]
pub(super) fn caret_text(kids: &[crate::ast::Node<'_>]) -> bool {
    matches!(kids.first(), Some(crate::ast::Node::Text(t)) if t.value.strip_prefix('^').is_some_and(|rest| {
        rest.chars().next().map_or(kids.len() == 1, char::is_whitespace)
    }))
}

#[cfg(test)]
pub(super) fn typed_caret_links<'a>(
    nodes: impl Iterator<Item = &'a crate::ast::Node<'a>>,
) -> Option<bool> {
    let mut json = false;
    for n in nodes {
        match typed_caret_link(n) {
            Some(true) => return Some(true),
            None => json = true,
            Some(false) => {}
        }
    }
    (!json).then_some(false)
}

/// Whether `node` or a node below it is link or span text starting with a caret that a pending text `^[` lets form
/// (C2-W-125 case eight).
pub(super) fn holds_caret_pair(node: V<'_>) -> bool {
    let kids = children(node);
    let leading = matches!(kind(node), NodeKind::Link | NodeKind::Span)
        && kids.first().is_some_and(|f| {
            kind(f) == NodeKind::Text
                && text(f).starts_with(ch::CARET)
                && forms_in_pending_note(kids)
        });
    leading || (kind(node) != NodeKind::InlineFootnote && kids.iter().any(holds_caret_pair))
}

/// C2-I-087, C2-I-089: the label behind `[^` runs to the next `]`, so in a pending note the pair of `kids` forms only
/// where that label is empty or where the content spells a `]` before its own closer.
fn forms_in_pending_note(kids: Arr<'_>) -> bool {
    let lone = kids.len() == 1
        && kids.first().is_some_and(|f| {
            text(f)
                .strip_prefix(ch::CARET)
                .is_some_and(|label| label.trim_matches([' ', '\t', '\n']).is_empty())
        });
    lone || spells_closer(kids)
}

/// Whether the written content holds a bare `]`. A text `]` without its `[` takes a backslash and does not count.
fn spells_closer(nodes: Arr<'_>) -> bool {
    let mut depth = 0usize;
    nodes.iter().any(|node| {
        if kind(node) != NodeKind::Text {
            return node_spells_closer(node);
        }
        text(node).bytes().any(|b| {
            depth += usize::from(b == byte::LBRACKET);
            b == byte::RBRACKET && depth > 0
        })
    })
}

fn node_spells_closer(node: N<'_>) -> bool {
    super::closing_mark(kind(node)) == Some(byte::RBRACKET)
        || kind(node) == NodeKind::FootnoteRef
        || text(node).contains(ch::RBRACKET)
        || s(node, "href").is_some_and(|href| href.contains(ch::RBRACKET))
        || spells_closer(children(node))
}

/// C2-W-125 case eight: the trials of a round that escaped an early note closer read the note it undoes.
pub fn drop_early_trials(c: &mut Check<'_>) {
    if c.early_closers == 0 {
        return;
    }
    for (n, at) in std::mem::take(&mut c.trials) {
        c.drop_escape(id(n), at);
        if let Some(m) = c.marks.get_mut(&id(n)) {
            m.remove(&at);
        }
    }
}

/// A later trial was inferred before the earlier direct repair was written.
/// Stage B verifies the complete direct candidate before admitting it.
pub fn drop_dependent_trials(c: &mut Check<'_>) {
    let trial_keys: HashSet<_> = c.trials.iter().map(|(node, at)| (id(*node), *at)).collect();
    let direct = |key: &(usize, usize)| !trial_keys.contains(key) && !c.sign_escapes.contains(key);
    if !c.escapes.iter().any(|(node, at)| direct(&(id(*node), *at))) {
        return;
    }
    for (node, at) in c.escapes.clone() {
        if trial_keys.contains(&(id(node), at)) {
            c.drop_escape(id(node), at);
            if let Some(marks) = c.marks.get_mut(&id(node)) {
                marks.remove(&at);
            }
        }
    }
}

pub(super) fn sigil_of(b: &[u8], at: usize) -> u8 {
    at.checked_sub(1)
        .and_then(|p| b.get(p))
        .copied()
        .filter(|&b| grammar::BRACKET_SIGILS.has(b))
        .unwrap_or(0)
}

pub(super) fn bracket_run(b: &[u8], at: usize) -> (usize, usize) {
    let in_run = |k: usize| {
        b.get(k) == Some(&byte::LBRACKET)
            || (b
                .get(k)
                .is_some_and(|&byte| grammar::BRACKET_SIGILS.has(byte))
                && b.get(k + 1) == Some(&byte::LBRACKET))
    };
    let mut start = at;
    while start > 0 && in_run(start - 1) {
        start -= 1;
    }
    let mut end = at + 1;
    while end < b.len() && in_run(end) {
        end += 1;
    }
    (start, end)
}

pub(super) fn escape_footnote_brackets<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    at: usize,
    end: usize,
) {
    let b = text(node).as_bytes();
    for k in at + 1..end {
        if b.get(k) != Some(&byte::LBRACKET) {
            continue;
        }
        if b.get(k + 1) != Some(&byte::CARET) || k + 2 >= end {
            return;
        }
        escape_at(w, c, node, k);
    }
}

pub(super) fn escape_brackets<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    at: usize,
    a: &Built,
) {
    let b = text(node).as_bytes();
    let (start, end) = bracket_run(b, at);
    if !b.get(end..).is_some_and(|r| r.contains(&byte::RBRACKET)) {
        return;
    }
    if a.kind == NodeKind::FootnoteRef {
        escape_footnote_brackets(w, c, node, at, end);
        return;
    }
    // A closer inside the construct can take the next bracket after this one
    // is escaped; the next parse must decide whether it reports that opener.
    if a.holds_closer {
        return;
    }
    let sigil = sigil_of(b, at);
    let opens = |k: usize| {
        sigil_of(b, k) == sigil && (sigil == byte::CARET || b.get(k + 1) != Some(&byte::CARET))
    };
    let mut k = at;
    while k > start {
        k -= 1;
        if b.get(k) != Some(&byte::LBRACKET) {
            continue;
        }
        if !opens(k) {
            break;
        }
        escape_at(w, c, node, k);
    }
    for k in at + 1..end {
        if b.get(k) != Some(&byte::LBRACKET) {
            continue;
        }
        if !opens(k) {
            return;
        }
        escape_at(w, c, node, k);
    }
}

pub(super) fn escape_following_runs<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    from: usize,
    width: usize,
) {
    let b = text(node).as_bytes();
    let mut starts = Vec::new();
    let mut start = b
        .get(from..)
        .and_then(|r| r.iter().position(|&x| x == byte::TICK))
        .map(|p| p + from);
    while let Some(st) = start {
        let mut end = st + 1;
        while b.get(end) == Some(&byte::TICK) {
            end += 1;
        }
        if end - st != width {
            return;
        }
        starts.push(st);
        start = b
            .get(end..)
            .and_then(|r| r.iter().position(|&x| x == byte::TICK))
            .map(|p| p + end);
    }
    for &st in starts.iter().take(starts.len().saturating_sub(1)) {
        escape_at(w, c, node, st);
    }
}

pub(super) fn last_bare_backtick(source: &str) -> Option<usize> {
    let mut slashes = 0;
    let mut last = None;
    for (at, &b) in source.as_bytes().iter().enumerate() {
        if b == byte::TICK && slashes % 2 == 0 {
            last = Some(at);
        }
        slashes = if b == b'\\' { slashes + 1 } else { 0 };
    }
    last
}

pub(super) fn escape_backticks<'t>(
    w: &Writer<'t>,
    c: &mut Check<'t>,
    node: N<'t>,
    at: usize,
    a: &Built,
    last_bare: Option<usize>,
) {
    let b = text(node).as_bytes();
    let mut run = at;
    while b.get(run) == Some(&byte::TICK) {
        run += 1;
    }
    let Some(source) = c.source.clone() else {
        return;
    };
    let Some(pos) = a.start else {
        escape_following_runs(w, c, node, run, run - at);
        return;
    };
    let src = source.as_bytes();
    let Some(mut start) = src
        .get(pos.min(src.len())..)
        .and_then(|r| r.iter().position(|&x| x == byte::TICK))
        .map(|p| p + pos)
    else {
        return;
    };
    let end = start + run - at;
    while start < end && src.get(start) == Some(&byte::TICK) {
        start += 1;
    }
    if start != end || src.get(end) == Some(&byte::TICK) {
        return;
    }
    if last_bare.is_some_and(|l| l >= end) {
        return;
    }
    for k in at + 1..run {
        escape_at(w, c, node, k);
    }
}

/// Extends the escapes of the chains that this round places by those the procedure would place behind each.
pub fn extend_chains<'t>(w: &Writer<'t>, c: &mut Check<'t>) {
    if c.chains.is_empty() {
        return;
    }
    let placed: AddrSet<(usize, usize)> = c.escapes.iter().map(|(n, at)| (id(n), *at)).collect();
    let last_bare = c.source.as_deref().and_then(last_bare_backtick);
    let chains = std::mem::take(&mut c.chains);
    for (node, at, a) in &chains {
        if !placed.contains(&(id(node), *at)) {
            continue;
        }
        if text(node).as_bytes().get(*at) == Some(&byte::TICK) {
            escape_backticks(w, c, *node, *at, a, last_bare);
        } else {
            escape_brackets(w, c, *node, *at, a);
        }
    }
    c.chains = chains;
}
