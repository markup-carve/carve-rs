//! The content of a leaf block or a title, whose last nodes stand at a line end.

use super::{
    Arr, BARE_BREAKS, CLASS_BREAKS, N, NodeKind, V, Writer, children, empty_wrapper,
    ends_with_fold, fallback, invisible_text, is_behind_comment, kind, text, text_suffix, trim_end,
    write_inlines,
};
use crate::write::note_pairs::writes_fallback;

/// The source of the content of a text leaf: no space or tab of text stands at its end (C2-W-022).
pub(in crate::write) fn write_content<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    flags: u32,
) -> String {
    let nodes = &*super::without_empty_pairs(w, nodes, flags);
    if nodes.is_empty() {
        return String::new();
    }
    w.sources.line_ends_behind.next = true;
    let mut out = write_inlines(w, nodes, flags);
    // C2-W-124: in a line block a soft break starts a new line, also at the end.
    let in_line_block = w.sources.in_line_block;
    let kept = if in_line_block {
        nodes
    } else {
        without_end_breaks(nodes)
    };
    drop_end_breaks(&mut out, nodes.get(kept.len()..).unwrap_or_default());
    let Some(&last) = kept.last() else {
        return out;
    };
    if kind(last) != NodeKind::HardBreak {
        if kind(last) == NodeKind::Text || ends_with_fold(w, last) {
            out.truncate(trim_end(&out).len());
        }
        if !in_line_block {
            // C2-W-020: the line feeds of a text and the breaks of a lost wrapper start no line at the end.
            out.truncate(out.trim_end_matches('\n').len());
        } else if ends_in_caps_break(last) && out.ends_with('\n') {
            // A line of a line block ends once.
            out.pop();
        }
        return out;
    }
    // C2-I-102: no line ending stands behind the last break of the content.
    let bare = flags & BARE_BREAKS != 0 || is_behind_comment(kept, kept.len() - 1, flags);
    end_in_hard_break(out, bare)
}

/// Whether small caps end `node`, which have no marks of their own, with a hard break.
fn ends_in_caps_break(node: N<'_>) -> bool {
    kind(node) == NodeKind::SmallCaps
        && children(node)
            .last()
            .is_some_and(|last| kind(last) == NodeKind::HardBreak || ends_in_caps_break(last))
}

/// Drops the line that each soft break of `behind` starts at the end of `out` (C2-W-020).
fn drop_end_breaks(out: &mut String, behind: &[N<'_>]) {
    for _ in behind.iter().filter(|n| kind(**n) == NodeKind::SoftBreak) {
        out.truncate(out.strip_suffix('\n').unwrap_or(out).len());
    }
}

/// The content `out`, which ends in a hard break, without the line ending behind it (C2-I-102).
fn end_in_hard_break(out: String, bare: bool) -> String {
    if !out.ends_with('\n') {
        return out;
    }
    let b = out.as_bytes();
    let before = b.len().checked_sub(3).and_then(|i| b.get(i)).copied();
    let spelled =
        out.ends_with("\\\n") && (out.len() == 2 || matches!(before, Some(b'\n' | b' ' | b'\t')));
    let trimmed = out.get(..out.len() - 1).unwrap_or("");
    if bare && !spelled {
        format!("{trimmed}\\")
    } else {
        trimmed.to_string()
    }
}

/// `nodes` without the soft breaks and the empty texts at their end, which write nothing that reads back.
pub(in crate::write) fn without_end_breaks<'a, 'v>(nodes: &'a [V<'v>]) -> &'a [V<'v>] {
    let kept = nodes
        .iter()
        .rposition(|n| kind(*n) != NodeKind::SoftBreak && !invisible_text(*n));
    nodes.get(..kept.map_or(0, |at| at + 1)).unwrap_or(nodes)
}

/// Whether `node` is a text of blanks alone, which reads back at no edge of a line.
pub(in crate::write) fn is_blank_text(node: V<'_>) -> bool {
    kind(node) == NodeKind::Text
        && !text_suffix(node)
        && text(node).trim_matches([' ', '\t']).is_empty()
}

/// `nodes` without the soft breaks and the empty texts at both ends.
pub(in crate::write) fn without_breaks_around<'a, 'v>(nodes: &'a [V<'v>]) -> &'a [V<'v>] {
    let nodes = without_end_breaks(nodes);
    let start = nodes
        .iter()
        .position(|n| kind(*n) != NodeKind::SoftBreak && !invisible_text(*n));
    nodes.get(start.unwrap_or(0)..).unwrap_or(nodes)
}

/// The `nodes` of a line of a line block that are written: behind the hard break that ends it, nothing starts a line.
pub(in crate::write) fn line_nodes<'a, 'v>(nodes: &'a [V<'v>]) -> &'a [V<'v>] {
    let last = nodes.iter().rposition(|node| !writes_no_content(*node));
    match last.and_then(|at| nodes.get(at)) {
        Some(node) if kind(*node) == NodeKind::HardBreak => {
            nodes.get(..=last.unwrap_or(0)).unwrap_or(nodes)
        }
        _ => nodes,
    }
}

/// Whether `nodes` write nothing but line ends, so a marker before them would stand alone and read as text.
pub(in crate::write) fn is_blank_content(nodes: Arr<'_>) -> bool {
    nodes.iter().all(writes_no_content)
}

pub(in crate::write) fn writes_no_content(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::Text => invisible_text(node),
        NodeKind::SoftBreak => true,
        NodeKind::SmallCaps | NodeKind::InlineExtension => {
            bare_content(node).is_some_and(is_blank_content)
        }
        _ => empty_wrapper(node),
    }
}

/// The nodes that `node` writes without a mark of its own.
pub(in crate::write) fn bare_content(node: V<'_>) -> Option<Arr<'_>> {
    match kind(node) {
        NodeKind::SmallCaps => Some(children(node)),
        NodeKind::InlineExtension if writes_fallback(node) => Some(fallback(node)),
        _ => None,
    }
}

/// The source of the quoted title `nodes`. C2-I-102: a hard break that ends it is a backslash and one space, which
/// needs no line ending.
pub(in crate::write) fn write_title<'t>(w: &mut Writer<'t>, nodes: &[N<'t>], flags: u32) -> String {
    let nodes = &*super::without_empty_pairs(w, nodes, flags);
    let mut out = write_inlines(w, nodes, flags & !(BARE_BREAKS | CLASS_BREAKS));
    let ends_in_break = nodes
        .iter()
        .rfind(|node| !invisible_text(**node))
        .is_some_and(|last| kind(*last) == NodeKind::HardBreak);
    if ends_in_break && out.ends_with('\n') {
        out.pop();
        out.push(' ');
    }
    out
}
