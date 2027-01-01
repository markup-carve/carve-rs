//! The line comment, whose value is written on one line, and the places it takes a space at.

use super::place::Place;
use super::{
    Arr, BARE_BREAKS, CLASS_BREAKS, IN_CELL, N, NodeKind, PIPED_CELL, TICKED_CELL, V, Writer,
    cell_value, ch, id, invisible_text, kind, lose, s, text, trim_end, write_inlines,
};
use crate::write::grammar::LINE_COMMENT;

/// C2-W-022, C2-W-117: a line comment. A space stands in place of each line feed (carve#8620), and a value that ends
/// with a space or a tab loses it.
pub(in crate::write) fn line_comment_text(w: &mut Writer<'_>, node: V<'_>, value: &str) -> String {
    trim_end(&open_line_comment(w, node, value)).to_string()
}

/// [`line_comment_text`] before other content of its line, where the space for a line feed at the end stays.
pub(super) fn open_line_comment(w: &mut Writer<'_>, node: V<'_>, value: &str) -> String {
    let kept = trim_end(value);
    if kept.len() != value.len() || value.contains('\n') {
        lose(w, node, Some("value"));
    }
    spelled_line_comment(node, value)
}

/// The spelling of [`open_line_comment`] without its report.
pub(super) fn spelled_line_comment(node: V<'_>, value: &str) -> String {
    let written = if ends_folded(text(node)) {
        value
    } else {
        trim_end(value)
    };
    if written.is_empty() {
        LINE_COMMENT.into()
    } else {
        format!("%% {}", written.replace('\n', " "))
    }
}

/// The value of a comment node. C2-B-169: in a row that its comments split, a pipe that separates cells takes a
/// backslash, which stays in the value.
pub(super) fn cell_comment(w: &mut Writer<'_>, node: V<'_>, flags: u32) -> String {
    let value = cell_value(w, node, text(node), flags);
    if flags & PIPED_CELL == 0 || !value.contains(ch::PIPE) {
        return value;
    }
    // A backtick of another cell can pair with one in this value, so no code span of its own protects a pipe.
    let separators = if flags & TICKED_CELL == 0 {
        crate::block::table::separators(&value)
    } else {
        crate::block::table::separators(&value.replace(ch::TICK, " "))
    };
    if separators.is_empty() {
        return value;
    }
    lose(w, node, Some("value"));
    let mut out = String::with_capacity(value.len() + separators.len());
    let mut from = 0;
    for at in separators {
        out.push_str(value.get(from..at).unwrap_or_default());
        out.push('\\');
        from = at;
    }
    out.push_str(value.get(from..).unwrap_or_default());
    out
}

/// Whether the last line feed of a comment value has only blanks behind it.
fn ends_folded(value: &str) -> bool {
    value
        .rsplit_once('\n')
        .is_some_and(|(_, behind)| trim_end(behind).is_empty())
}

/// Whether the output of `node` ends with the space that stands for a line feed of a line comment.
pub(super) fn ends_with_fold(w: &mut Writer<'_>, node: V<'_>) -> bool {
    if is_line_comment(node) {
        return ends_folded(text(node));
    }
    super::place::content(w, node)
        .and_then(Arr::last)
        .is_some_and(|last| ends_with_fold(w, last))
}

pub(in crate::write) fn is_line_comment(node: V<'_>) -> bool {
    kind(node) == NodeKind::Comment && s(node, "form") != Some("braced")
}

/// C2-W-059: a space behind the content `out` of `nodes` where the backslash that ends its last line comment would
/// escape the quote or the bracket after it.
pub(in crate::write) fn space_before_closer(out: &mut String, nodes: Option<Arr<'_>>) {
    let last = nodes.and_then(|nodes| {
        nodes
            .iter()
            .rfind(|&node| !invisible_text(node) && !super::holds_nothing(node))
    });
    if last.is_some_and(is_line_comment) && crate::pair_marks::escaped(out, out.len()) {
        out.push(' ');
    }
}

/// The source of the content of a pair or a bracket, which stands behind its opener.
pub(in crate::write) fn write_enclosed<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    flags: u32,
) -> String {
    w.sources.list_start = Place::ENCLOSED;
    write_inlines(w, nodes, flags)
}

/// The source of the content of a table cell, which ends its line.
pub(in crate::write) fn write_cell_inlines<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    flags: u32,
) -> String {
    w.sources.line_ends_behind.next = true;
    let mut out = write_inlines(w, nodes, flags | IN_CELL);
    if nodes.last().is_some_and(|last| ends_with_fold(w, *last)) {
        out.truncate(trim_end(&out).len());
    }
    out
}

/// The spelling of the break `nodes[at]` where its place decides it.
pub(super) fn placed_break(
    w: &mut Writer<'_>,
    nodes: &[N<'_>],
    at: usize,
    flags: u32,
    (line_start, last): (bool, Option<char>),
) -> Option<&'static str> {
    let &node = nodes.get(at)?;
    let in_cell = flags & IN_CELL != 0;
    if kind(node) != NodeKind::HardBreak {
        // The comment may end in a backslash, which is no hard break of the row.
        let behind_comment = in_cell
            && kind(node) == NodeKind::SoftBreak
            && at
                .checked_sub(1)
                .and_then(|before| nodes.get(before))
                .is_some_and(|&before| is_line_comment(before));
        return behind_comment.then_some(" ");
    }
    if in_cell && w.sources.held_breaks.contains(&id(node)) {
        lose(w, node, None);
        return Some("\\ ");
    }
    // C2-I-102: in a hard-break block a line ending alone at the start of a line is a blank line.
    if line_start || (flags & BARE_BREAKS != 0 && matches!(last, Some(' ' | '\t'))) {
        return Some("\\\n");
    }
    is_behind_comment(nodes, at, flags).then_some("\n")
}

/// Whether the hard break `nodes[at]` is a bare line end in the class form, as the line comment before it would take a
/// backslash.
pub(super) fn is_behind_comment(nodes: &[N<'_>], at: usize, flags: u32) -> bool {
    let before = at.checked_sub(1).and_then(|before| nodes.get(before));
    flags & CLASS_BREAKS != 0 && before.is_some_and(|&node| is_line_comment(node))
}
