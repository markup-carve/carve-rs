//! Inline spellings used to check a nested block opener.
use super::super::code_value::join_blank_lines;
use super::super::inline::code_span;
use super::{N, NodeKind, V, byte, ch, children, closing_mark, has, is_break, kind, refs, text};

/// The rest of a line behind its first text run, as far as the line test needs it (C2-B-118, C2-B-166): a verbatim
/// node by its spelling, a paired span by its mark and text, another node by a letter. A node it cannot tell ends the
/// rest with a letter.
pub(super) fn rest_of_line(nodes: &[N<'_>], out: &mut String) {
    for &n in nodes {
        if is_break(Some(n)) {
            return;
        }
        if kind(n) == NodeKind::Text {
            match text(n).split_once('\n') {
                Some((head, _)) => return out.push_str(head),
                None => out.push_str(text(n)),
            }
            continue;
        }
        if !spell_on_line(n, out) {
            out.push('x');
            return;
        }
    }
}

/// Attributes follow a node, so they cannot make a fence behind it valid; they are left out.
fn spell_on_line(n: N<'_>, out: &mut String) -> bool {
    let code = || n.get("value").and_then(V::as_str).map(code_span);
    match kind(n) {
        t if inline_sigil(t).is_some() => {
            out.push(inline_sigil(t).unwrap_or_default());
            true
        }
        NodeKind::Code => {
            out.push_str(&code_span(&join_blank_lines(text(n))));
            true
        }
        NodeKind::Math => code().is_some_and(|c| {
            out.push_str(if crate::write::node::flag(n, "display") {
                "$$"
            } else {
                "$"
            });
            out.push_str(&c);
            true
        }),
        NodeKind::LiteralInline => code().is_some_and(|c| {
            out.push('!');
            out.push_str(&c);
            true
        }),
        t if t != NodeKind::Link
            && t != NodeKind::Span
            && closing_mark(t).is_some_and(|m| m != byte::RBRACKET) =>
        {
            let Some(m) = closing_mark(t) else {
                return false;
            };
            out.push(char::from(m));
            let start = out.len();
            if !span_text(n, out) {
                out.truncate(start);
                return false;
            }
            if let Some(head) = out.get(start..).and_then(|inner| inner.find('\n')) {
                out.truncate(start + head);
                return true;
            }
            out.push('x');
            true
        }
        _ => {
            !holds_tick(n) && {
                out.push('x');
                true
            }
        }
    }
}

/// The text a paired span holds, a break as a line feed and other markup as `x`; false where a verbatim node or a
/// node holding a backtick stands in it.
fn span_text(n: N<'_>, out: &mut String) -> bool {
    for &child in &refs(children(n)) {
        match kind(child) {
            NodeKind::Text => out.push_str(text(child)),
            NodeKind::SoftBreak | NodeKind::HardBreak => out.push('\n'),
            NodeKind::Code | NodeKind::Math | NodeKind::LiteralInline | NodeKind::RawInline => {
                return false;
            }
            _ if has(child, "children") => {
                if !span_text(child, out) {
                    return false;
                }
            }
            _ if holds_tick(child) => return false,
            _ => out.push('x'),
        }
    }
    true
}

fn holds_tick(n: N<'_>) -> bool {
    let mut tick = false;
    n.each(&mut |_, v| {
        tick = tick || v.as_str().is_some_and(|s| s.contains(ch::TICK));
    });
    tick || refs(children(n)).iter().any(|&c| holds_tick(c))
}

/// A letter would turn the preceding colon run into a named div.
fn inline_sigil(node: NodeKind) -> Option<char> {
    match node {
        NodeKind::Tag => Some('#'),
        NodeKind::Mention => Some('@'),
        NodeKind::Image => Some('!'),
        NodeKind::Link => Some('['),
        _ => None,
    }
}
