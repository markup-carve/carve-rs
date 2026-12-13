//! The inline nodes as Carve source (C2-W-069 to C2-W-080, C2-W-116). A line
//! break of the content is a line feed in the string; the block that holds the
//! content places the lines.

use super::attrs::{BlockParts, brace_block, plain_block, quoted_ticks};
use super::node::{N, attrs, children, has, id, s, text, ty, written_inlines};
use super::state::{Writer, lose, trim_end};
use crate::ast::NodeKind;
use crate::block::line::Cursor;
use crate::block::shapes::{MarkerKind, div_opener, list_marker};
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::kind;

/// The content stands in a table cell: a pipe in text takes a backslash (C2-W-098).
pub const IN_CELL: u32 = 1;
pub const IN_EMPHASIS: u32 = 2;
pub const IN_STRONG: u32 = 4;
/// C2-W-080: a hard break is the bare line ending.
pub const BARE_BREAKS: u32 = 8;
pub const IN_BRACKET: u32 = 16;
/// C2-W-117: inside the body of a figure group.
pub const IN_FIGURE_GROUP: u32 = 32;
/// C2-I-089: inside an inline footnote, where a caret pair opens nothing.
pub const IN_NOTE: u32 = 64;
/// C2-B-169: a cell of a row whose quoted titles pair a backtick across a cell pipe; each such backtick is escaped.
pub const TICKED_CELL: u32 = 128;
/// C2-W-125 case one: the list ends at the closing mark of the emphasis or strong around it, not at a nested closer.
pub const AT_PAIRED_END: u32 = 256;
/// The flags of content written inside another inline node.
const INLINE_CONTAINERS: u32 = IN_EMPHASIS | IN_STRONG | IN_BRACKET | IN_NOTE | AT_PAIRED_END;

#[derive(Default)]
struct BraceQuote {
    at: usize,
    brace: bool,
    quote: u8,
}

/// C2-I-033: a quoted brace value is opaque, including its backslashes.
fn in_quoted_brace(value: &[u8], at: usize, c: &mut BraceQuote) -> bool {
    while c.at < at {
        let code = value.get(c.at).copied().unwrap_or(0);
        if c.quote != 0 {
            if code == b'\\' {
                c.at += 2;
                continue;
            }
            if code == c.quote {
                c.quote = 0;
            }
        } else if code == b'{' {
            c.brace = true;
        } else if code == b'}' {
            c.brace = false;
        } else if c.brace && (code == b'"' || code == b'\'') {
            c.quote = code;
        }
        c.at += 1;
    }
    c.quote != 0
}

/// C2-W-097: a backslash that the next character of the same text would make an escape is written twice.
fn doubles(value: &[u8], at: usize, c: &mut BraceQuote) -> bool {
    let Some(&next) = value.get(at + 1) else {
        return false;
    };
    (next == b' ' || next.is_ascii_punctuation()) && !in_quoted_brace(value, at, c)
}

/// An opaque quoted value keeps its authored backslash, which also shields the pipe in a table cell.
fn quoted_pipe_already_escaped(value: &[u8], at: usize, c: &mut BraceQuote) -> bool {
    if at == 0 || value.get(at - 1) != Some(&b'\\') || !in_quoted_brace(value, at, c) {
        return false;
    }
    let backslashes = value
        .get(..at)
        .unwrap_or(&[])
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count();
    backslashes % 2 == 1
}

fn always_escaped(value: &[u8], at: usize, flags: u32, c: &mut BraceQuote) -> bool {
    let code = value.get(at).copied().unwrap_or(0);
    (code == b'\\' && doubles(value, at, c))
        || (flags & IN_CELL != 0 && code == b'|' && !quoted_pipe_already_escaped(value, at, c))
}

/// The index of the first entry of `offsets` that is not below `from`.
pub fn first_from(offsets: &[usize], from: usize) -> usize {
    offsets.partition_point(|&o| o < from)
}

/// The offsets of `node` that take a backslash: those asked for and those of C2-W-097, C2-W-098.
pub fn escape_offsets(w: &Writer<'_>, node: V<'_>, flags: u32) -> Vec<usize> {
    let escapes = w.escapes_of(node);
    let bytes = text(node).as_bytes();
    let mut out = Vec::new();
    let mut next = 0;
    let mut cursor = BraceQuote::default();
    for at in 0..bytes.len() {
        let asked = escapes.get(next) == Some(&at);
        if asked {
            next += 1;
        }
        if asked || always_escaped(bytes, at, flags, &mut cursor) {
            out.push(at);
        }
    }
    out
}

/// The text `value[from, to)` with the backslashes it needs.
fn escaped(w: &Writer<'_>, node: V<'_>, value: &str, from: usize, to: usize, flags: u32) -> String {
    let escapes = w.escapes_of(node);
    let bytes = value.as_bytes();
    let mut out = String::with_capacity(to.saturating_sub(from) + 4);
    let mut next = first_from(escapes, from);
    let mut start = from;
    let mut cursor = BraceQuote::default();
    for at in from..to {
        let asked = escapes.get(next) == Some(&at);
        if asked {
            next += 1;
        }
        if !asked && !always_escaped(bytes, at, flags, &mut cursor) {
            continue;
        }
        out.push_str(value.get(start..at).unwrap_or(""));
        out.push('\\');
        start = at;
    }
    out.push_str(value.get(start..to).unwrap_or(""));
    out
}

/// The offset in the value of the text `node` behind the `bytes` bytes of its
/// spelling that start at `from`, or `None` where no character ends there.
pub fn spelled_end(
    w: &Writer<'_>,
    node: V<'_>,
    from: usize,
    bytes: usize,
    flags: u32,
) -> Option<usize> {
    let value = text(node);
    let raw = value.as_bytes();
    let escapes = w.escapes_of(node);
    let mut next = first_from(escapes, from);
    let mut rest = bytes;
    let mut at = from;
    let mut cursor = BraceQuote::default();
    while rest > 0 && at < raw.len() {
        let asked = escapes.get(next) == Some(&at);
        if asked {
            next += 1;
        }
        let cost = 1 + usize::from(asked || always_escaped(raw, at, flags, &mut cursor));
        rest = rest.checked_sub(cost)?;
        at += 1;
    }
    (rest == 0 && value.is_char_boundary(at)).then_some(at)
}

fn text_node(w: &Writer<'_>, node: V<'_>, flags: u32) -> String {
    let value = text(node);
    let points = if flags & IN_CELL == 0 {
        None
    } else {
        w.wrap_points.as_ref().and_then(|p| p.get(&id(node)))
    };
    if points.is_none()
        && !w.has_escapes(node)
        && !value.contains('\\')
        && (flags & IN_CELL == 0 || !value.contains('|'))
    {
        return value.to_string();
    }
    let mut out = String::new();
    let mut from = 0;
    for &point in points.into_iter().flatten() {
        // C2-L-021: the joining space before the fragment is the line break of the continuation row.
        out.push_str(&escaped(
            w,
            node,
            value,
            from,
            from.max(point.saturating_sub(1)),
            flags,
        ));
        out.push('\n');
        from = point;
    }
    out.push_str(&escaped(w, node, value, from, value.len(), flags));
    out
}

/// C2-I-023, C2-I-024: a line comment that starts or ends the content of a span.
pub fn edge_comment(node: V<'_>) -> bool {
    let c = children(node);
    let line = |n: Option<V<'_>>| {
        n.is_some_and(|n| kind(n) == NodeKind::Comment && s(n, "form") == Some("line"))
    };
    line(c.first()) || line(c.last())
}

/// Whether emphasis (bit 1) and strong (bit 2) occur below `node` (C2-W-070).
pub fn kinds_below(w: &mut Writer<'_>, node: V<'_>) -> u8 {
    if let Some(&k) = w.kinds_below.get(&id(node)) {
        return k;
    }
    let mut kinds = 0;
    for c in children(node) {
        match kind(c) {
            NodeKind::Emphasis => kinds |= 1,
            NodeKind::Strong => kinds |= 2,
            _ => {}
        }
        if has(c, "children") {
            kinds |= kinds_below(w, c);
        }
    }
    w.kinds_below.insert(id(node), kinds);
    kinds
}

pub fn braced_pair(w: &mut Writer<'_>, node: V<'_>, flags: u32, bit: u8, inside: u32) -> bool {
    let mark = if bit == 2 { '*' } else { '/' };
    let anyway = flags & inside != 0
        || kinds_below(w, node) & bit != 0
        || edge_comment(node)
        || edge_mark(node, mark)
        || lone_nested_mark(node, mark)
        || nested_combined_run(node, mark)
        || braced_by_content(node, mark)
        || parent_mark_at_edge(node, flags, mark)
        || nested_pairing_mark(node, mark);
    if anyway {
        w.braced_anyway.insert(id(node));
        return true;
    }
    w.form(node) > 0
}

/// C2-W-069: content that starts and ends with the mark of the pair around it would join that pair's delimiters.
fn parent_mark_at_edge(node: V<'_>, flags: u32, mark: char) -> bool {
    let c = children(node);
    if c.len() < 2 {
        return false;
    }
    let parent = match mark {
        '/' if flags & IN_STRONG != 0 => '*',
        '*' if flags & IN_EMPHASIS != 0 => '/',
        _ => return false,
    };
    let edge = |n: Option<V<'_>>, at_end: bool| {
        n.is_some_and(|n| {
            kind(n) == NodeKind::Text
                && if at_end {
                    text(n).ends_with(parent)
                } else {
                    text(n).starts_with(parent)
                }
        })
    };
    edge(c.first(), false) && edge(c.last(), true)
}

/// A delimiter in the text of any nested span, as a deletion, can pair with this pair's bare closer.
fn nested_pairing_mark(node: V<'_>, mark: char) -> bool {
    let mut pending: Vec<V<'_>> = children(node)
        .iter()
        .filter(|child| kind(*child) != NodeKind::Text)
        .collect();
    while let Some(child) = pending.pop() {
        if kind(child) == NodeKind::Text && pairing_text(text(child), mark) {
            return true;
        }
        pending.extend(children(child).iter());
    }
    false
}

/// A nested text mark pairs at either edge of its text, or behind a character that is no space and before one.
fn pairing_text(value: &str, mark: char) -> bool {
    value.char_indices().any(|(at, ch)| {
        if ch != mark {
            return false;
        }
        if at == 0 || at + ch.len_utf8() == value.len() {
            return true;
        }
        let before = value[..at].chars().next_back();
        let after = value[at + 1..].chars().next();
        before.is_some_and(|c| !crate::chars::is_flank_space(c))
            && after.is_some_and(crate::chars::is_flank_space)
    })
}

/// A text mark beside a nested pair can join that pair's own delimiter run.
fn nested_combined_run(node: V<'_>, mark: char) -> bool {
    let items = children(node);
    items.iter().enumerate().any(|(at, item)| {
        kind(item) == NodeKind::Text
            && text(item).ends_with(mark)
            && items.get(at + 1).is_some_and(|next| {
                matches!(kind(next), NodeKind::Emphasis | NodeKind::Strong)
                    && children(next).iter().any(|child| {
                        kind(child) == NodeKind::Text
                            && text(child).contains(if mark == '*' { '/' } else { '*' })
                    })
            })
    })
}

/// A single inner mark joins the combined token around it unless the outer pair is braced.
fn lone_nested_mark(node: V<'_>, mark: char) -> bool {
    let outer = children(node);
    let Some(child) = outer.first().filter(|_| outer.len() == 1) else {
        return false;
    };
    if !matches!(kind(child), NodeKind::Emphasis | NodeKind::Strong) {
        return false;
    }
    let inner = children(child);
    inner.len() == 1
        && inner
            .first()
            .is_some_and(|n| kind(n) == NodeKind::Text && text(n).as_bytes() == [mark as u8])
}

/// C2-W-069: the node's own mark needs a braced form only where a text child can pair with it.
pub fn braced_by_content(node: V<'_>, mark: char) -> bool {
    edge_space(node) || holds_pairing_mark(children(node), mark)
}

fn holds_pairing_mark(nodes: Arr<'_>, mark: char) -> bool {
    nodes.iter().enumerate().any(|(index, node)| {
        if kind(node) != NodeKind::Text {
            return false;
        }
        // A mark split from the smart punctuation behind it can pair in the bare form.
        if text(node).ends_with(mark)
            && nodes
                .get(index + 1)
                .is_some_and(|n| kind(n) == NodeKind::SmartPunctuation)
        {
            return true;
        }
        let mut chars = text(node).chars().peekable();
        let mut previous = None;
        let next = nodes.get(index + 1).filter(|n| kind(*n) == NodeKind::Text);
        while let Some(ch) = chars.next() {
            let following = chars.peek().copied();
            if ch == mark
                && let Some(before) = previous
                && before != mark
                && before != '{'
            {
                if let Some(after) = following {
                    if mark_inside_text_pairs(before, after, mark) {
                        return true;
                    }
                } else if !crate::chars::is_flank_space(before)
                    && next.is_some_and(|n| text(n).starts_with('}'))
                {
                    return true;
                }
            }
            previous = Some(ch);
        }
        false
    })
}

fn mark_inside_text_pairs(before: char, after: char, mark: char) -> bool {
    (crate::chars::is_word(before) && crate::chars::is_word(after))
        || (!crate::chars::is_word(before) && !crate::chars::is_flank_space(after) && after != mark)
        || (after == '}' && !crate::chars::is_flank_space(before))
}

/// C2-W-069 with C2-I-047, C2-I-048 and C2-I-050 (carve#6482): a bare mark does not open before whitespace or a
/// joining character, nor close behind whitespace, so the form is braced before any repair round.
fn edge_space(node: V<'_>) -> bool {
    let c = children(node);
    let opens = c.first().is_some_and(|n| match kind(n) {
        NodeKind::Text => text(n)
            .chars()
            .next()
            .is_some_and(|ch| crate::chars::is_flank_space(ch) || crate::chars::is_joining(ch)),
        NodeKind::SoftBreak | NodeKind::NonBreakingSpace => true,
        _ => false,
    });
    opens
        || c.last().is_some_and(|n| match kind(n) {
            NodeKind::Text => text(n)
                .chars()
                .next_back()
                .is_some_and(crate::chars::is_flank_space),
            NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::NonBreakingSpace => true,
            _ => false,
        })
}

/// C2-W-069 (carve#6469): a content that starts or ends with the node's own mark would pair with the opener or
/// closer beside it, so the node is braced, whatever stands behind it.
fn edge_mark(node: V<'_>, mark: char) -> bool {
    let c = children(node);
    c.first()
        .is_some_and(|n| kind(n) == NodeKind::Text && text(n).starts_with(mark))
        || c.last().is_some_and(|n| {
            kind(n) == NodeKind::Text
                && text(n).ends_with(mark)
                && !text(n).trim_end_matches(mark).ends_with('{')
        })
}

pub fn refs(nodes: Arr<'_>) -> Vec<V<'_>> {
    nodes.iter().collect()
}

/// C2-W-116: a node that needs content and has none is left out.
fn content_of<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    let c = children(node);
    if c.is_empty() {
        lose(w, node, None);
        return None;
    }
    Some(write_inlines(w, &refs(c), flags))
}

fn paired<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    flags: u32,
    mark: char,
    bit: u8,
    inside: u32,
) -> String {
    let Some(content) = content_of(w, node, flags | inside | AT_PAIRED_END) else {
        return String::new();
    };
    if braced_pair(w, node, flags, bit, inside) {
        enclosed(&['{', mark], &content, &[mark, '}'])
    } else {
        enclosed(&[mark], &content, &[mark])
    }
}

fn enclosed(open: &[char], content: &str, close: &[char]) -> String {
    let mut out = String::with_capacity(content.len() + 4 * (open.len() + close.len()));
    out.extend(open);
    out.push_str(content);
    out.extend(close);
    out
}

fn braced<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32, open: char, close: char) -> String {
    content_of(w, node, flags)
        .map_or_else(String::new, |c| enclosed(&['{', open], &c, &[close, '}']))
}

/// C2-W-059: a braced comment, written `{%%}` when its value is empty. C2-W-022: a value that starts with a line break
/// takes no space after `{%`, which would end the line; the reader removes that space anyway (C2-A-074).
pub fn braced_comment(value: &str) -> String {
    if value.is_empty() {
        "{%%}".into()
    } else if value.starts_with('\n') {
        format!("{{%{value} %}}")
    } else {
        format!("{{% {value} %}}")
    }
}

/// C2-W-077: the shortest backtick run that does not occur in `value`, with padding where the ends need it.
pub fn code_span(value: &str) -> String {
    let mut taken = std::collections::HashSet::new();
    let mut run = 0usize;
    for b in value.bytes().chain(std::iter::once(0)) {
        if b == b'`' {
            run += 1;
        } else {
            if run > 0 {
                taken.insert(run);
            }
            run = 0;
        }
    }
    let mut length = 1;
    while taken.contains(&length) {
        length += 1;
    }
    let mut out = String::with_capacity(value.len() + 2 * length + 2);
    out.extend(std::iter::repeat_n('`', length));
    if value.starts_with('`') {
        out.push(' ');
    }
    out.push_str(value);
    if value.ends_with('`') {
        out.push(' ');
    }
    out.extend(std::iter::repeat_n('`', length));
    out
}

/// C2-W-077: a space and a backtick at either end lose that space on read-back (C2-I-016).
fn unspellable_code(value: &str) -> bool {
    value.starts_with(" `") || value.ends_with("` ")
}

fn span_value(w: &mut Writer<'_>, node: V<'_>, flags: u32) -> String {
    let spelled = cell_value(w, node, text(node), flags);
    if unspellable_code(&spelled) {
        lose(w, node, Some("value"));
    }
    code_span(&spelled)
}

/// C2-W-067, C2-I-120: a line feed has no spelling in a cell; a space stands in its place.
fn cell_value(w: &mut Writer<'_>, node: V<'_>, value: &str, flags: u32) -> String {
    if flags & IN_CELL == 0 || !value.contains('\n') {
        return value.to_string();
    }
    lose(w, node, Some("value"));
    value.replace('\n', " ")
}

/// C2-I-013: a destination reads only the escaped parenthesis and the escaped backslash; C2-W-098: in a cell a pipe too.
fn destination(value: &str, pipes: bool) -> String {
    let bytes = value.as_bytes();
    let mut unmatched = std::collections::HashSet::new();
    let mut open = Vec::new();
    for (at, &b) in bytes.iter().enumerate() {
        if b == b'(' {
            open.push(at);
        } else if b == b')' && open.pop().is_none() {
            unmatched.insert(at);
        }
    }
    unmatched.extend(open);
    let mut out = String::with_capacity(value.len());
    for (at, c) in value.char_indices() {
        let next = bytes.get(at + 1).copied().unwrap_or(b')');
        if unmatched.contains(&at)
            || (c == '\\' && (b"()\\".contains(&next) || (pipes && next == b'|')))
            || (pipes && c == '|')
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn escape_pipes(value: &str) -> String {
    value.replace('|', "\\|")
}

/// C2-I-076, C2-I-079: a backslash at the end of a label would take its closing bracket.
pub fn label_text(key: &str) -> String {
    if crate::pair_marks::escaped(key, key.len()) {
        format!("{key} ")
    } else {
        key.to_string()
    }
}

fn reference_label(node: V<'_>, key: &str, pipes: bool) -> String {
    match s(node, "refForm") {
        Some("collapsed") => return "[]".into(),
        Some("shortcut") => return String::new(),
        _ => {}
    }
    let label = if pipes {
        escape_pipes(key)
    } else {
        key.to_string()
    };
    // C2-I-078: a label that starts with a caret or an at-sign is no reference label.
    if key.starts_with('^') || key.starts_with('@') {
        format!("[ {}]", label_text(&label))
    } else {
        format!("[{}]", label_text(&label))
    }
}

/// C2-W-117: a title with a line break has no spelling; the tail writes its breaks as spaces.
fn lose_broken_title<'v>(w: &mut Writer<'_>, node: impl Into<V<'v>>) {
    let node: V<'v> = node.into();
    if !has(node, "key") && s(node, "tooltip").is_some_and(|t| t.contains(['\r', '\n'])) {
        lose(w, node, Some("tooltip"));
    }
}

/// C2-W-073, C2-W-074: the link tail, or the label of a reference.
pub fn target(node: V<'_>, href: &str, flags: u32) -> String {
    let pipes = flags & IN_CELL != 0;
    let ticks = flags & TICKED_CELL != 0;
    if let Some(key) = s(node, "key") {
        return reference_label(node, key, pipes);
    }
    // C2-I-069: a link tail occupies one line. Keep the link when only its title cannot be spelled.
    let title = s(node, "tooltip").map_or(String::new(), |t| {
        if t.contains(['\r', '\n']) {
            let t = t.replace("\r\n", " ").replace(['\r', '\n'], " ");
            format!(" {}", quoted_ticks(&t, pipes, ticks))
        } else {
            format!(" {}", quoted_ticks(t, pipes, ticks))
        }
    });
    format!("({}{title})", destination(href, pipes))
}

/// C2-W-075, C2-W-084: the verbatim text of a reference, where the sidecar holds it.
pub fn raw_reference(w: &Writer<'_>, node: V<'_>, flags: u32) -> Option<String> {
    w.recorded_raw(node)?;
    verbatim_reference(w, node, flags)
}

/// The verbatim text of a reference as the writer spells it (C2-W-022, C2-W-067).
fn verbatim_reference(w: &Writer<'_>, node: V<'_>, flags: u32) -> Option<String> {
    if !has(node, "key") || w.form(node) > 0 {
        return None;
    }
    let raw = w.fact(node)?.raw_ref.as_ref()?;
    if !raw.contains('\n') {
        return Some(raw.clone());
    }
    if flags & IN_CELL != 0 {
        let mut out = String::new();
        for (i, part) in raw.split('\n').enumerate() {
            if i > 0 {
                out = trim_end(&out).to_string();
                out.push(' ');
                out.push_str(part.trim_start_matches([' ', '\t']));
            } else {
                out.push_str(part);
            }
        }
        return Some(out);
    }
    Some(trim_line_ends(raw))
}

/// C2-W-022: no space or tab at the end of a line, except one an odd run of backslashes escapes.
fn trim_line_ends(raw: &str) -> String {
    let mut out = String::new();
    let lines: Vec<&str> = raw.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    for (i, line) in lines.iter().enumerate() {
        if i == last {
            out.push_str(line);
            break;
        }
        let b = line.as_bytes();
        let mut cut = b.len();
        while cut > 0 && matches!(b.get(cut - 1), Some(b' ' | b'\t')) {
            cut -= 1;
        }
        let mut slashes = 0;
        while cut > slashes && b.get(cut - 1 - slashes) == Some(&b'\\') {
            slashes += 1;
        }
        if slashes % 2 == 1 && b.get(cut) == Some(&b' ') {
            cut += 1;
        }
        out.push_str(line.get(..cut).unwrap_or(""));
        out.push('\n');
    }
    out
}

/// C2-I-079: a collapsed or shortcut reference whose key, its content, starts with a caret.
pub fn key_is_content(node: V<'_>) -> bool {
    matches!(s(node, "refForm"), Some("collapsed" | "shortcut"))
        && s(node, "key").is_some_and(|k| k.starts_with('^'))
}

/// Whether the text of the link `node` is a caret that reads as no footnote key bare: the caret alone or before a
/// space (C2-W-125 case eight).
#[cfg(test)]
pub fn leading_caret(node: V<'_>) -> bool {
    let kids = children(node);
    kids.first().is_some_and(|f| {
        kind(f) == NodeKind::Text
            && text(f)
                .strip_prefix('^')
                .is_some_and(|rest| match rest.chars().next() {
                    None => kids.len() == 1,
                    Some(c) => c.is_whitespace(),
                })
    })
}

/// C2-W-125 case five: an unescaped leading caret of link or span text reads as a footnote reference.
fn escape_leading_caret(w: &mut Writer<'_>, kids: Arr<'_>, flags: u32) {
    if flags & IN_NOTE != 0 {
        return;
    }
    if let Some(first) = kids.first()
        && kind(first) == NodeKind::Text
        && text(first).starts_with('^')
        && w.escapes_of(first).first() != Some(&0)
    {
        w.add_escape(first, 0);
    }
}

#[derive(Clone, Copy)]
enum BracketPlace<'t> {
    Text(N<'t>, usize),
    Count(usize),
}

#[derive(Default)]
struct BracketScan<'t> {
    open: Vec<BracketPlace<'t>>,
    size: usize,
    lone: Vec<(N<'t>, usize)>,
    lone_count: usize,
}

fn pop_brackets(scan: &mut BracketScan<'_>, count: usize) {
    let mut left = count.min(scan.size);
    scan.size -= left;
    while left > 0 {
        match scan.open.pop() {
            Some(BracketPlace::Text(..)) => left -= 1,
            Some(BracketPlace::Count(n)) if n > left => {
                scan.open.push(BracketPlace::Count(n - left));
                left = 0;
            }
            Some(BracketPlace::Count(n)) => left -= n,
            None => break,
        }
    }
}

fn counted_brackets(scan: &mut BracketScan<'_>, (closers, openers): (usize, usize)) {
    scan.lone_count += closers.saturating_sub(scan.size);
    pop_brackets(scan, closers);
    if openers == 0 {
        return;
    }
    if let Some(BracketPlace::Count(n)) = scan.open.last_mut() {
        *n += openers;
    } else {
        scan.open.push(BracketPlace::Count(openers));
    }
    scan.size += openers;
}

fn link_bracket_counts<'t>(w: &mut Writer<'t>, link: N<'t>) -> (usize, usize) {
    if let Some(&counts) = w.link_brackets.get(&id(link)) {
        return counts;
    }
    let mut scan = BracketScan::default();
    scan_link_brackets(w, children(link), &mut scan);
    let counts = (scan.lone_count, scan.size);
    w.link_brackets.insert(id(link), counts);
    counts
}

/// Scan one link label. Counts stand in for the brackets of a nested link to keep deep scans linear.
fn scan_link_brackets<'t>(
    w: &mut Writer<'t>,
    nodes: impl IntoIterator<Item = N<'t>>,
    scan: &mut BracketScan<'t>,
) {
    for node in nodes {
        match kind(node) {
            NodeKind::Text => {
                for (at, ch) in text(node).bytes().enumerate() {
                    if ch == b'[' {
                        scan.open.push(BracketPlace::Text(node, at));
                        scan.size += 1;
                    } else if ch == b']' {
                        if scan.size > 0 {
                            pop_brackets(scan, 1);
                        } else {
                            scan.lone.push((node, at));
                            scan.lone_count += 1;
                        }
                    }
                }
            }
            // A nested link bounds no pairs (carve#6544): text brackets on either side pair through it.
            NodeKind::Link => {
                let counts = link_bracket_counts(w, node);
                counted_brackets(scan, counts);
            }
            NodeKind::CitationGroup => {}
            NodeKind::Ruby => scan_link_brackets(w, written_inlines(node), scan),
            _ => scan_link_brackets(w, children(node), scan),
        }
    }
}

/// C2-W-125 case five: brackets of text without a partner in this link label
/// must not take the link's closer, including across a nested link boundary.
fn escape_lone_link_brackets<'t>(w: &mut Writer<'t>, link: N<'t>) {
    if !w.link_escapes.contains_key(&id(link)) {
        let mut scan = BracketScan::default();
        scan_link_brackets(w, children(link), &mut scan);
        let mut positions = scan.lone;
        positions.extend(scan.open.into_iter().filter_map(|p| match p {
            BracketPlace::Text(n, at) => Some((n, at)),
            BracketPlace::Count(_) => None,
        }));
        w.link_escapes.insert(id(link), positions);
    }
    if let Some(positions) = w.link_escapes.get(&id(link)).cloned() {
        for (node, at) in positions {
            w.add_escape(node, at);
        }
    }
}

fn link_node<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> String {
    if w.track_reference_hrefs
        && let (Some(key), Some(href)) = (s(node, "key"), s(node, "href"))
    {
        let form = s(node, "refForm");
        if w.reference_href_sample.get(key).copied() != Some((href, form)) {
            w.keyed_link_hrefs.push(node);
            w.reference_href_sample.insert(key, (href, form));
        }
    }
    if let Some(raw) = raw_reference(w, node, flags) {
        w.raw_refs.push(raw.clone());
        return raw;
    }
    // A backslash before the caret would change the key; the check places it only where the link needs it.
    if !key_is_content(node) {
        // C2-W-125 case eight: the caret behind a text note whose closers took the backslash stays bare.
        if !w.case_eight_links.contains(&id(node)) {
            escape_leading_caret(w, children(node), flags);
        }
    }
    w.saw_link = true;
    lose_broken_title(w, node);
    if w.link_bracket_fallback {
        escape_lone_link_brackets(w, node);
    }
    let content = write_inlines(w, &refs(children(node)), flags | IN_BRACKET);
    let mut out = collapsed_content(w, node, content, flags);
    out.insert(0, '[');
    out.push(']');
    out.push_str(&target(node, s(node, "href").unwrap_or(""), flags));
    out
}

/// C2-W-075: the content of a collapsed reference folds to its key (C2-I-079).
fn collapsed_content(w: &mut Writer<'_>, node: V<'_>, content: String, flags: u32) -> String {
    let Some(key) = s(node, "key") else {
        return content;
    };
    if s(node, "refForm") != Some("collapsed") || flags & IN_CELL != 0 || folds_to(&content, key) {
        return content;
    }
    for candidate in [escaped_like(&content, key), Some(key.to_string())]
        .into_iter()
        .flatten()
    {
        if reads_as_collapsed(w, node, &candidate, key) {
            return candidate;
        }
    }
    content
}

/// Bounds the parsed candidate cache; a larger or later candidate is still parsed normally.
const MAX_COLLAPSED_CANDIDATE_CHARS: usize = 1 << 18;

/// Taken again from the answer to the same question, the read is counted as the parse was.
fn reads_as_collapsed(w: &mut Writer<'_>, node: V<'_>, candidate: &str, key: &str) -> bool {
    let known = w
        .collapsed_reads
        .get(&id(node))
        .and_then(|asked| asked.iter().find(|(c, _)| c == candidate));
    if let Some(&(_, reads)) = known {
        w.parses += 1;
        w.work_chars = w
            .work_chars
            .saturating_add(candidate.len() + "[][]\n".len());
        return reads;
    }
    let cached = w
        .collapsed_candidates
        .get(key)
        .and_then(|by_source| by_source.get(candidate));
    let reads = if let Some(parsed) = cached {
        w.parses += 1;
        w.work_chars = w
            .work_chars
            .saturating_add(candidate.len() + "[][]\n".len());
        parsed
            .as_ref()
            .is_some_and(|link| super::node::lists_equal(children(V::Json(link)), children(node)))
    } else {
        let text = format!("[{candidate}][]\n");
        let keys = std::iter::once(key.to_string()).collect();
        let chunk = super::check::Chunk::new(text);
        let parsed = children(chunk.parse_keys(w, Some(&keys)))
            .single()
            .and_then(|p| children(p).single())
            .filter(|link| kind(*link) == NodeKind::Link && s(*link, "key") == Some(key));
        let reads =
            parsed.is_some_and(|link| super::node::lists_equal(children(link), children(node)));
        let retained = candidate.len().saturating_add(key.len());
        if w.collapsed_candidate_chars.saturating_add(retained) <= MAX_COLLAPSED_CANDIDATE_CHARS {
            w.collapsed_candidate_chars += retained;
            w.collapsed_candidates
                .entry(key.to_string())
                .or_default()
                .insert(candidate.to_string(), parsed.map(V::to_value));
        }
        reads
    };
    w.collapsed_reads
        .entry(id(node))
        .or_default()
        .push((candidate.to_string(), reads));
    reads
}

/// `crate::chars::fold_label(text) == key`, stopping at the first character that differs: the content of a link
/// can run to the whole paragraph.
fn folds_to(text: &str, key: &str) -> bool {
    let k = key.as_bytes();
    let mut at = 0;
    let mut space = false;
    let mut started = false;
    let mut buf = [0u8; 4];
    for c in text.chars() {
        if matches!(c, ' ' | '\t' | '\n') {
            space = true;
            continue;
        }
        if space && started {
            if k.get(at) != Some(&b' ') {
                return false;
            }
            at += 1;
        }
        space = false;
        started = true;
        let bytes = c.encode_utf8(&mut buf).as_bytes();
        if k.get(at..at + bytes.len()) != Some(bytes) {
            return false;
        }
        at += bytes.len();
    }
    at == k.len()
}

fn is_label_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n')
}

/// C2-I-001, C2-I-079: the content with the escapes the key holds, or `None`.
fn escaped_like(content: &str, key: &str) -> Option<String> {
    let c = content.as_bytes();
    let k = key.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(c.len());
    let (mut at, mut ki) = (0usize, 0usize);
    while let Some(&ch) = c.get(at) {
        (at, ki) = if is_label_space(ch) {
            label_space_run(c, k, at, ki, &mut out)?
        } else {
            label_char(c, k, at, ki, &mut out)?
        };
    }
    let out = String::from_utf8(out).ok()?;
    (ki == k.len() && folds_to(&out, key)).then_some(out)
}

fn label_space_run(
    c: &[u8],
    k: &[u8],
    at: usize,
    ki: usize,
    out: &mut Vec<u8>,
) -> Option<(usize, usize)> {
    let mut end = at;
    while c.get(end).is_some_and(|&b| is_label_space(b)) {
        end += 1;
    }
    out.extend_from_slice(c.get(at..end)?);
    let skip = ki > 0 && end < c.len() && k.get(ki) == Some(&b' ');
    Some((end, ki + usize::from(skip)))
}

fn label_char(
    c: &[u8],
    k: &[u8],
    at: usize,
    ki: usize,
    out: &mut Vec<u8>,
) -> Option<(usize, usize)> {
    let ch = *c.get(at)?;
    let next = c.get(at + 1).copied();
    if ch == b'\\'
        && next.is_some_and(|n| n != b'\\' && n.is_ascii_punctuation() && k.get(ki) == Some(&n))
    {
        out.push(next.unwrap_or(b' '));
        return Some((at + 2, ki + 1));
    }
    let escape = k.get(ki) == Some(&b'\\')
        && k.get(ki + 1) == Some(&ch)
        && ch != b'\\'
        && ch.is_ascii_punctuation();
    if !escape && k.get(ki) != Some(&ch) {
        return None;
    }
    if escape {
        out.push(b'\\');
    }
    out.push(ch);
    Some((at + 1, ki + if escape { 2 } else { 1 }))
}

fn image_node(w: &mut Writer<'_>, node: V<'_>, flags: u32) -> String {
    if !has(node, "alt") && !super::node::flag(node, "decorative") {
        w.unknown_alts.insert(id(node));
    }
    if !has(node, "src") && !has(node, "key") {
        w.unknown_srcs.insert(id(node));
    }
    if let Some(raw) = raw_reference(w, node, flags) {
        w.raw_refs.push(raw.clone());
        return format!("!{raw}");
    }
    let pipes = flags & IN_CELL != 0;
    lose_broken_title(w, node);
    let alt = image_alt(w, node);
    let alt = collapsed_alt(w, node, alt);
    let alt = if pipes { escape_pipes(&alt) } else { alt };
    format!(
        "![{alt}]{}",
        target(node, s(node, "src").unwrap_or(""), flags)
    )
}

fn collapsed_alt(w: &mut Writer<'_>, node: V<'_>, alt: String) -> String {
    let Some(key) = s(node, "key") else {
        return alt;
    };
    if s(node, "refForm") != Some("collapsed") || folds_to(&alt, key) {
        return alt;
    }
    let keys = std::iter::once(key.to_string()).collect();
    let chunk = super::check::Chunk::new(format!("![{key}][]\n"));
    let ok = children(chunk.parse_keys(w, Some(&keys)))
        .single()
        .and_then(|p| children(p).single())
        .is_some_and(|img| {
            kind(img) == NodeKind::Image
                && s(img, "key") == Some(key)
                && s(img, "alt") == Some(s(node, "alt").unwrap_or(""))
        });
    if ok { key.to_string() } else { alt }
}

/// The end of the code span, braced comment, autolink or cross-reference that opens at `at` of `text` (C2-I-005):
/// `Some(0)` if none opens, `None` if a code span or comment has no closer.
fn atom_end(text: &str, at: usize) -> Option<usize> {
    let alt = text.as_bytes();
    let ch = alt.get(at).copied();
    if ch == Some(b'<') {
        return Some(match crate::inline::angle(text, at) {
            Some(
                crate::inline::Angle::Xref { end, .. } | crate::inline::Angle::Autolink { end, .. },
            ) => end,
            None => 0,
        });
    }
    if ch == Some(b'{') && matches!(alt.get(at + 1), Some(b'#' | b'%')) {
        let mark = alt.get(at + 1).copied().unwrap_or(b'#');
        let tail = alt.get(at + 2..).unwrap_or(&[]);
        return tail
            .windows(2)
            .position(|w| w.first() == Some(&mark) && w.get(1) == Some(&b'}'))
            .map(|p| at + 2 + p + 2);
    }
    if ch != Some(b'`') || (at > 0 && alt.get(at - 1) == Some(&b'`')) {
        return Some(0);
    }
    let mut size = 1;
    while alt.get(at + size) == Some(&b'`') {
        size += 1;
    }
    let mut next = at + size;
    while next < alt.len() {
        if alt.get(next) != Some(&b'`') {
            next += 1;
            continue;
        }
        let mut length = 1;
        while alt.get(next + length) == Some(&b'`') {
            length += 1;
        }
        if length == size {
            return Some(next + size);
        }
        next += length;
    }
    None
}

fn raw_atoms(text: &str, lone: &mut AddrSet<usize>) -> Vec<bool> {
    let alt = text.as_bytes();
    let mut raw = vec![false; alt.len()];
    let mut at = 0;
    while at < alt.len() {
        match atom_end(text, at) {
            Some(0) => {}
            Some(end) => {
                for r in raw.iter_mut().take(end).skip(at) {
                    *r = true;
                }
                at = end;
                continue;
            }
            None => {
                lone.insert(at);
                while alt.get(at) == Some(&b'`') && alt.get(at + 1) == Some(&b'`') {
                    at += 1;
                    lone.insert(at);
                }
            }
        }
        at += 1;
    }
    raw
}

/// The brackets of `alt` outside raw content that have no partner in it. A `[^` and its partner read as a footnote
/// label, so a `]` right behind `[^` counts as lone, and with `swap` a lone `]` after such a pair takes over its `[`.
fn unpartnered(alt: &[u8], raw: &[bool], lone: &mut AddrSet<usize>, swap: bool) {
    let mut open: Vec<usize> = Vec::new();
    let mut notes: Vec<usize> = Vec::new();
    let mut at = 0;
    while let Some(&ch) = alt.get(at) {
        if raw.get(at) == Some(&true) {
        } else if ch == b'[' {
            open.push(at);
        } else if ch != b']' {
        } else if at >= 2 && alt.get(at - 1) == Some(&b'^') && open.last() == Some(&(at - 2)) {
            lone.insert(at);
        } else if let Some(opener) = open.pop() {
            at = close_bracket(alt, opener, at, &mut notes, raw);
        } else {
            let swapped = if swap { notes.pop() } else { None };
            lone.insert(swapped.unwrap_or(at));
        }
        at += 1;
    }
    lone.extend(open);
}

/// C2-I-066 to C2-I-069: the end of the link tail whose `(` is at `at` of `alt`; it stands on one line. The writer
/// doubles every backslash before punctuation (C2-W-097), so no backslash of the alt escapes a parenthesis.
fn tail_end(alt: &[u8], at: usize) -> Option<usize> {
    let mut level = 0usize;
    let mut p = at + 1;
    while let Some(&c) = alt.get(p) {
        if is_label_space(c) {
            break;
        }
        if c == b'(' {
            level += 1;
        } else if c == b')' {
            if level == 0 {
                return Some(p + 1);
            }
            level -= 1;
        }
        p += 1;
    }
    if level == 0 && alt.get(p) == Some(&b' ') {
        title_tail_end(alt, p + 1)
    } else {
        None
    }
}

/// C2-I-068: the end of a quoted title at `at` of `alt`, optional spaces and `)`.
fn title_tail_end(alt: &[u8], at: usize) -> Option<usize> {
    let quote = *alt.get(at).filter(|&&q| q == b'"' || q == b'\'')?;
    let mut q = at + 1;
    while alt.get(q).is_some_and(|&c| c != quote && c != b'\n') {
        q += 1;
    }
    if alt.get(q) != Some(&quote) {
        return None;
    }
    q += 1;
    while alt.get(q) == Some(&b' ') {
        q += 1;
    }
    (alt.get(q) == Some(&b')')).then_some(q + 1)
}

/// Closes the pair `opener` at `at` and returns the offset the scan goes on from: a link tail glued to it is an atom.
fn close_bracket(
    alt: &[u8],
    opener: usize,
    at: usize,
    notes: &mut Vec<usize>,
    raw: &[bool],
) -> usize {
    if alt.get(opener + 1) == Some(&b'^') {
        notes.push(at);
        return at;
    }
    if alt.get(at + 1) != Some(&b'(') || raw.get(at + 1) == Some(&true) {
        return at;
    }
    tail_end(alt, at + 1).map_or(at, |end| end - 1)
}

/// The spellings of an alt text that [`alt_source`] can write.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AltForm {
    /// C2-W-097: each bracket without a partner takes a backslash.
    Clause,
    /// No bracket takes one.
    Bare,
    /// As `Clause`, but a lone `]` keeps its own backslash rather than the `]` of a `[^` pair.
    Unswapped,
    /// Every bracket outside raw content takes one.
    Every,
}

/// C2-W-097: alt text doubles a backslash before ASCII punctuation or at its
/// end, and escapes the brackets that `form` names.
fn alt_source(alt: &str, form: AltForm, escape_markers: bool) -> String {
    let bytes = alt.as_bytes();
    let mut lone = AddrSet::default();
    let raw = raw_atoms(alt, &mut lone);
    match form {
        AltForm::Clause => unpartnered(bytes, &raw, &mut lone, true),
        AltForm::Unswapped => unpartnered(bytes, &raw, &mut lone, false),
        AltForm::Every => lone.extend(
            bytes
                .iter()
                .enumerate()
                .filter(|&(at, &c)| raw.get(at) != Some(&true) && (c == b'[' || c == b']'))
                .map(|(at, _)| at),
        ),
        AltForm::Bare => {}
    }
    if escape_markers {
        alt_list_markers(alt, &mut lone);
    }
    let mut out = String::with_capacity(alt.len() + 4);
    for (at, ch) in alt.char_indices() {
        let next = bytes.get(at + 1);
        if (ch == '\\' && next.is_none_or(u8::is_ascii_punctuation)) || lone.contains(&at) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// C2-W-097: a later alt line that starts a list must keep that marker as text.
fn alt_list_markers(alt: &str, lone: &mut AddrSet<usize>) {
    let mut start = 0;
    for line in alt.split('\n') {
        if start > 0 && alt_fence_line(alt, start, line) {
            lone.insert(start);
        }
        if start > 0
            && let Some(marker) = list_marker(&Cursor::new(line, 0))
        {
            let delimiter = match marker.kind {
                MarkerKind::Bullet(_) => 0,
                MarkerKind::Ordered { .. } => {
                    line.bytes().take_while(u8::is_ascii_alphanumeric).count()
                }
            };
            lone.insert(start + delimiter);
        }
        start += line.len() + 1;
    }
}

fn alt_fence_line(alt: &str, start: usize, line: &str) -> bool {
    if line.starts_with("%%%") {
        return true;
    }
    if !line.starts_with(":::") {
        return false;
    }
    if start + line.len() == alt.len() {
        return div_opener(&Cursor::new(&format!("{line}]"), 0)).is_some();
    }
    div_opener(&Cursor::new(line, 0)).is_some()
}

/// C2-W-089, C2-W-097: the alt text of an image. The clause's bracket count cannot see every atom (a reference label
/// after `[^` is taken whole, C2-I-076), so where its spelling does not read back as the image with its alt, the first
/// of the bare, unswapped and every-bracket forms that does is taken.
fn image_alt(w: &mut Writer<'_>, node: V<'_>) -> String {
    let alt = s(node, "alt").unwrap_or("");
    // C2-W-075: a collapsed or shortcut alt is checked against its key by `collapsed_alt`.
    let keyed = matches!(s(node, "refForm"), Some("collapsed" | "shortcut"));
    // The folded alt itself is the key for these forms; an added escape changes lookup.
    let spelled = alt_source(alt, AltForm::Clause, !keyed);
    if keyed || !may_misread(alt) {
        return spelled;
    }
    let tail = if has(node, "key") { "[k]" } else { "()" };
    if reads_back_alt(w, &spelled, alt, tail) {
        return spelled;
    }
    for form in [AltForm::Bare, AltForm::Unswapped, AltForm::Every] {
        let candidate = alt_source(alt, form, !keyed);
        if candidate != spelled && reads_back_alt(w, &candidate, alt, tail) {
            return candidate;
        }
    }
    spelled
}

/// Whether `alt` holds a bracket beside a form that changes how brackets pair: a caret (C2-I-087, C2-I-089), a tail or
/// label glued to a closing bracket (C2-I-066, C2-I-072), or the opener of an atom (C2-I-005).
fn may_misread(alt: &str) -> bool {
    alt.contains(['[', ']']) && (alt.contains(['^', '(', '<', '`', '{']) || alt.contains("]["))
}

/// Whether `![spelled]` with `tail` reads as one image whose alt is `alt` (C2-I-074).
fn reads_back_alt(w: &mut Writer<'_>, spelled: &str, alt: &str, tail: &str) -> bool {
    let keys = std::iter::once("k".to_string()).collect();
    let chunk = super::check::Chunk::new(format!("![{spelled}]{tail}\n"));
    children(chunk.parse_keys(w, Some(&keys)))
        .single()
        .and_then(|p| children(p).single())
        .is_some_and(|img| kind(img) == NodeKind::Image && s(img, "alt") == Some(alt))
}

fn autolink_node(w: &mut Writer<'_>, node: V<'_>) -> String {
    let href = s(node, "href").unwrap_or("");
    let Some(t) = s(node, "text") else {
        return format!("<{href}>");
    };
    if href != format!("mailto:{t}") {
        lose(w, node, Some("text"));
    }
    href.strip_prefix("mailto:")
        .map_or_else(|| format!("<{href}>"), |rest| format!("<{rest}>"))
}

fn mention_node(w: &mut Writer<'_>, node: V<'_>) -> String {
    if has(node, "label") {
        lose(w, node, Some("label"));
    } else if s(node, "kind").is_some_and(|k| k != "user") {
        lose(w, node, Some("kind"));
    }
    format!("@{}", s(node, "target").unwrap_or(""))
}

/// C2-W-022, C2-W-117: a line comment; a value that ends with a space or a tab loses it.
pub fn line_comment_text(w: &mut Writer<'_>, node: V<'_>, value: &str) -> String {
    let kept = trim_end(value);
    if kept.len() != value.len() {
        lose(w, node, Some("value"));
    }
    if kept.is_empty() {
        "%%".into()
    } else {
        format!("%% {kept}")
    }
}

fn comment_node(w: &mut Writer<'_>, node: V<'_>, flags: u32) -> String {
    let value = cell_value(w, node, text(node), flags);
    // C2-W-005, C2-A-074: where a padded line reads as a block opener, the value stands glued to the marks.
    let glued = w.form(node) > 0 && !value.starts_with(' ') && !value.ends_with(' ');
    if s(node, "form") == Some("braced") {
        return if glued {
            format!("{{%{value}%}}")
        } else {
            braced_comment(&value)
        };
    }
    line_comment_text(w, node, &value)
}

fn abbreviation_node(w: &mut Writer<'_>, node: V<'_>) -> String {
    let key = s(node, "key").unwrap_or("");
    // C2-W-117: without a definition of its key the word reads back as text.
    if !super::scope::defines(&w.abbreviations, key) {
        lose(w, node, None);
    }
    key.to_string()
}

fn ruby_node<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> String {
    lose(w, node, None);
    mark_lost_content(w, node);
    let mut out = String::new();
    for pair in super::node::list(node, "pairs").unwrap_or_else(Arr::empty) {
        let base = write_inlines(
            w,
            &refs(super::node::list(pair, "base").unwrap_or_else(Arr::empty)),
            flags,
        );
        let annotation = write_inlines(
            w,
            &refs(super::node::list(pair, "annotation").unwrap_or_else(Arr::empty)),
            flags,
        );
        out.push_str(&base);
        out.push('(');
        out.push_str(&annotation);
        out.push(')');
    }
    out
}

/// C2-A-175: records the pair text of the lost `node`, which takes only bracket escapes (check.rs).
fn mark_lost_content(w: &mut Writer<'_>, node: N<'_>) {
    for child in written_inlines(node) {
        if kind(child) == NodeKind::Text {
            w.lost_content.insert(id(child));
        }
    }
}

/// C2-A-175: a node with no spelling of its own is its children, or its fallback.
fn children_only<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> String {
    lose(w, node, None);
    if kind(node) == NodeKind::SmallCaps {
        mark_lost_content(w, node);
    }
    let kids = super::node::list(node, "fallback").unwrap_or_else(|| children(node));
    write_inlines(w, &refs(kids), flags)
}

fn inline_extension<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> String {
    let name = s(node, "name").unwrap_or("");
    if !name.contains('.') {
        let content = write_inlines(w, &refs(children(node)), flags);
        return format!(":{name}[{content}]");
    }
    if let Some(source) = node
        .get("source")
        .filter(|src| s(src, "form") == Some("inline"))
    {
        let form = format!(
            ":{}[{}]",
            s(source, "name").unwrap_or(""),
            s(source, "body").unwrap_or("")
        );
        let same = w.extensions.is_empty() || {
            let chunk = super::check::Chunk::new(format!("{form}{}\n", plain_block(node)));
            children(chunk.parse(w)).single().is_some_and(|p| {
                kind(p) == NodeKind::Paragraph
                    && children(p)
                        .single()
                        .is_some_and(|x| super::extension::source_core_equivalent(w, node, Some(x)))
            })
        };
        if same {
            return form;
        }
    }
    lose(w, node, None);
    let kids = super::node::list(node, "fallback").unwrap_or_else(|| children(node));
    write_inlines(w, &refs(kids), flags)
}

fn own<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    Some(match kind(node) {
        NodeKind::Text => text_node(w, node, flags),
        NodeKind::SoftBreak => "\n".into(),
        NodeKind::HardBreak => if flags & BARE_BREAKS != 0 {
            "\n"
        } else {
            "\\\n"
        }
        .into(),
        NodeKind::Emphasis => paired(w, node, flags, '/', 1, IN_EMPHASIS),
        NodeKind::Strong => paired(w, node, flags, '*', 2, IN_STRONG),
        NodeKind::Underline => braced(w, node, flags, '_', '_'),
        NodeKind::Strike => braced(w, node, flags, '~', '~'),
        _ => return own_markup(w, node, flags),
    })
}

fn own_markup<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    Some(match kind(node) {
        NodeKind::Highlight => braced(w, node, flags, '=', '='),
        NodeKind::Superscript => braced(w, node, flags, '^', '^'),
        NodeKind::Subscript => braced(w, node, flags, ',', ','),
        NodeKind::Insert => braced(w, node, flags, '+', '+'),
        NodeKind::Delete => braced(w, node, flags, '-', '-'),
        NodeKind::CriticComment => format!("{{#{}#}}", cell_value(w, node, text(node), flags)),
        NodeKind::Span => format!("[{}]", write_inlines(w, &refs(children(node)), flags)),
        _ => return own_links(w, node, flags),
    })
}

fn own_links<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    Some(match kind(node) {
        NodeKind::Link => link_node(w, node, flags),
        NodeKind::Image => image_node(w, node, flags),
        NodeKind::InlineFootnote => format!(
            "^[{}]",
            write_inlines(w, &refs(children(node)), flags | IN_NOTE)
        ),
        NodeKind::InlineExtension => inline_extension(w, node, flags),
        NodeKind::FootnoteRef => format!("[^{}]", label_text(s(node, "key").unwrap_or(""))),
        NodeKind::Code => span_value(w, node, flags),
        NodeKind::LiteralInline => format!("!{}", span_value(w, node, flags)),
        NodeKind::Math => {
            let mark = if super::node::flag(node, "display") {
                "$$"
            } else {
                "$"
            };
            format!("{mark}{}", span_value(w, node, flags))
        }
        NodeKind::RawInline => format!(
            "{}{{={}}}",
            span_value(w, node, flags),
            s(node, "format").unwrap_or("")
        ),
        _ => return own_symbols(w, node, flags),
    })
}

fn own_symbols<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    Some(match kind(node) {
        NodeKind::Symbol => format!(":{}:", s(node, "name").unwrap_or("")),
        NodeKind::Mention => mention_node(w, node),
        NodeKind::Tag => format!("#{}", s(node, "name").unwrap_or("")),
        NodeKind::SnippetUse => crate::snippet::spelling(s(node, "name").unwrap_or("")),
        NodeKind::Autolink => autolink_node(w, node),
        NodeKind::Xref => format!("</#{}>", s(node, "key").unwrap_or("")),
        _ => return own_misc(w, node, flags),
    })
}

fn own_misc<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    Some(match kind(node) {
        NodeKind::NonBreakingSpace => "\\ ".into(),
        NodeKind::SmartPunctuation => super::smart::source(node).to_string(),
        NodeKind::Abbreviation => abbreviation_node(w, node),
        // The mark of a caption number is the first bare `#` of the caption (C2-B-207).
        NodeKind::CaptionNumber => "#".into(),
        NodeKind::Comment => comment_node(w, node, flags),
        NodeKind::CitationGroup => {
            lose(w, node, None);
            s(node, "raw").unwrap_or("").to_string()
        }
        NodeKind::Ruby => ruby_node(w, node, flags),
        // No wildcard: a node type added to the schema fails this match until the writer spells it.
        NodeKind::AbbreviationDef
        | NodeKind::Admonition
        | NodeKind::Autolink
        | NodeKind::BlockExtension
        | NodeKind::BlockQuote
        | NodeKind::Caption
        | NodeKind::CellParagraph
        | NodeKind::Citation
        | NodeKind::CitationDefinition
        | NodeKind::Code
        | NodeKind::CodeBlock
        | NodeKind::CriticComment
        | NodeKind::DefinitionDescription
        | NodeKind::DefinitionList
        | NodeKind::DefinitionTerm
        | NodeKind::Delete
        | NodeKind::Directive
        | NodeKind::Div
        | NodeKind::Document
        | NodeKind::Emphasis
        | NodeKind::FigureGroup
        | NodeKind::Footnote
        | NodeKind::FootnoteRef
        | NodeKind::Frontmatter
        | NodeKind::HardBreak
        | NodeKind::Heading
        | NodeKind::Highlight
        | NodeKind::Image
        | NodeKind::Include
        | NodeKind::InlineExtension
        | NodeKind::InlineFootnote
        | NodeKind::Insert
        | NodeKind::LeafExtension
        | NodeKind::Line
        | NodeKind::LineBlock
        | NodeKind::Link
        | NodeKind::LinkReferenceDefinition
        | NodeKind::List
        | NodeKind::ListItem
        | NodeKind::LiteralInline
        | NodeKind::Math
        | NodeKind::Mention
        | NodeKind::Paragraph
        | NodeKind::RawBlock
        | NodeKind::RawInline
        | NodeKind::RubyPair
        | NodeKind::Section
        | NodeKind::SmallCaps
        | NodeKind::SnippetDefinition
        | NodeKind::SnippetUse
        | NodeKind::SoftBreak
        | NodeKind::Span
        | NodeKind::Strike
        | NodeKind::Strong
        | NodeKind::Subscript
        | NodeKind::Superscript
        | NodeKind::Symbol
        | NodeKind::Table
        | NodeKind::TableBody
        | NodeKind::TableCell
        | NodeKind::TableColumn
        | NodeKind::TableFoot
        | NodeKind::TableHead
        | NodeKind::TableRow
        | NodeKind::Tag
        | NodeKind::Text
        | NodeKind::ThematicBreak
        | NodeKind::Underline
        | NodeKind::Xref
        | NodeKind::Unknown => return None,
    })
}

/// Whether a node of type `kind` has a spelling in inline content. No wildcard: a node type added to the
/// schema fails this match until it is classified.
pub const fn is_inline_node(kind: NodeKind) -> bool {
    match kind {
        NodeKind::Abbreviation
        | NodeKind::Autolink
        | NodeKind::CaptionNumber
        | NodeKind::CitationGroup
        | NodeKind::Code
        | NodeKind::Comment
        | NodeKind::CriticComment
        | NodeKind::Delete
        | NodeKind::Emphasis
        | NodeKind::FootnoteRef
        | NodeKind::HardBreak
        | NodeKind::Highlight
        | NodeKind::Image
        | NodeKind::InlineExtension
        | NodeKind::InlineFootnote
        | NodeKind::Insert
        | NodeKind::Link
        | NodeKind::LiteralInline
        | NodeKind::Math
        | NodeKind::Mention
        | NodeKind::NonBreakingSpace
        | NodeKind::RawInline
        | NodeKind::Ruby
        | NodeKind::SmallCaps
        | NodeKind::SmartPunctuation
        | NodeKind::SnippetUse
        | NodeKind::SoftBreak
        | NodeKind::Span
        | NodeKind::Strike
        | NodeKind::Strong
        | NodeKind::Subscript
        | NodeKind::Superscript
        | NodeKind::Symbol
        | NodeKind::Tag
        | NodeKind::Text
        | NodeKind::Underline
        | NodeKind::Xref => true,
        NodeKind::AbbreviationDef
        | NodeKind::Admonition
        | NodeKind::BlockExtension
        | NodeKind::BlockQuote
        | NodeKind::Caption
        | NodeKind::CellParagraph
        | NodeKind::Citation
        | NodeKind::CitationDefinition
        | NodeKind::CodeBlock
        | NodeKind::DefinitionDescription
        | NodeKind::DefinitionList
        | NodeKind::DefinitionTerm
        | NodeKind::Directive
        | NodeKind::Div
        | NodeKind::Document
        | NodeKind::FigureGroup
        | NodeKind::Footnote
        | NodeKind::Frontmatter
        | NodeKind::Heading
        | NodeKind::Include
        | NodeKind::LeafExtension
        | NodeKind::Line
        | NodeKind::LineBlock
        | NodeKind::LinkReferenceDefinition
        | NodeKind::List
        | NodeKind::ListItem
        | NodeKind::Paragraph
        | NodeKind::RawBlock
        | NodeKind::RubyPair
        | NodeKind::Section
        | NodeKind::SnippetDefinition
        | NodeKind::Table
        | NodeKind::TableBody
        | NodeKind::TableCell
        | NodeKind::TableColumn
        | NodeKind::TableFoot
        | NodeKind::TableHead
        | NodeKind::TableRow
        | NodeKind::ThematicBreak
        | NodeKind::Unknown => false,
    }
}

fn write_inline_into<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32, out: &mut String) {
    let start = out.len();
    write_node_into(w, node, flags, out);
    if let Some(spellings) = w.inline_spellings.as_mut()
        && w.spelling_ids.contains(&id(node))
    {
        spellings.insert(
            (id(node), flags),
            out.get(start..).unwrap_or("").to_string(),
        );
    }
}

fn write_node_into<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32, out: &mut String) {
    #[cfg(test)]
    super::INLINE_WRITES.with(|c| c.set(c.get() + 1));
    let spelled = own_into(w, node, flags & !AT_PAIRED_END, out);
    if !spelled {
        out.push_str(&children_only(w, node, flags));
    }
    if !spelled || matches!(kind(node), NodeKind::Ruby | NodeKind::CitationGroup) {
        return;
    }
    let no_attrs = match node {
        V::Node(n) => n.attrs().is_none(),
        _ => attrs(node).is_none(),
    };
    // C2-I-036, C2-W-117: an atom that hosts no attribute block leaves its attributes out.
    if (!no_attrs || node.get("lang").is_some() || node.get("dir").is_some())
        && NO_HOSTS.contains(&kind(node))
    {
        lose_atom_attributes(w, node);
        return;
    }
    if no_attrs {
        match s(node, "lang") {
            None => {
                if kind(node) == NodeKind::Span {
                    out.push_str("{}");
                }
                return;
            }
            Some("") => {
                out.push_str("{:}");
                return;
            }
            _ => {}
        }
    }
    // C2-W-076: the attribute block is glued to its host. C2-I-040: a span takes the block with no part.
    let block = brace_block(
        node,
        &BlockParts {
            pipes: flags & IN_CELL != 0,
            ..BlockParts::default()
        },
    );
    if kind(node) == NodeKind::Span && block.is_empty() {
        out.push_str("{}");
    } else {
        out.push_str(&block);
    }
}

/// [`own`] written onto `out`; false, with nothing written, where `own` gives `None`.
fn own_into<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32, out: &mut String) -> bool {
    let (open, close) = match kind(node) {
        NodeKind::Underline => ('_', '_'),
        NodeKind::Strike => ('~', '~'),
        NodeKind::Highlight => ('=', '='),
        NodeKind::Superscript => ('^', '^'),
        NodeKind::Subscript => (',', ','),
        NodeKind::Insert => ('+', '+'),
        NodeKind::Delete => ('-', '-'),
        NodeKind::Emphasis => return paired_into(w, node, flags, ('/', 1, IN_EMPHASIS), out),
        NodeKind::Strong => return paired_into(w, node, flags, ('*', 2, IN_STRONG), out),
        _ => {
            let Some(part) = own(w, node, flags) else {
                return false;
            };
            out.push_str(&part);
            return true;
        }
    };
    let c = children(node);
    if c.is_empty() {
        lose(w, node, None);
        return true;
    }
    out.push('{');
    out.push(open);
    write_kids_into(w, c, flags, out);
    out.push(close);
    out.push('}');
    true
}

fn write_kids_into<'t>(w: &mut Writer<'t>, kids: Arr<'t>, flags: u32, out: &mut String) {
    let mut list = w.kid_lists.pop().unwrap_or_default();
    list.extend(kids.iter());
    write_inlines_into(w, &list, flags, out);
    list.clear();
    w.kid_lists.push(list);
}

/// [`paired`] written onto `out`: the opener goes in once the content is written.
fn paired_into<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    flags: u32,
    (mark, bit, inside): (char, u8, u32),
    out: &mut String,
) -> bool {
    let c = children(node);
    if c.is_empty() {
        lose(w, node, None);
        return true;
    }
    let start = out.len();
    write_kids_into(w, c, flags | inside | AT_PAIRED_END, out);
    if braced_pair(w, node, flags, bit, inside) {
        out.insert(start, mark);
        out.insert(start, '{');
        out.push(mark);
        out.push('}');
    } else {
        out.insert(start, mark);
        out.push(mark);
    }
    true
}

/// C2-W-112: the code span `nodes[at]` has the code span behind it glued to it.
pub fn joins_next_code(nodes: &[N<'_>], at: usize) -> bool {
    let Some(&node) = nodes.get(at) else {
        return false;
    };
    kind(node) == NodeKind::Code
        && plain_block(node).is_empty()
        && nodes.get(at + 1).is_some_and(|n| kind(n) == NodeKind::Code)
}

/// A joined code run reads back with its first node carrying all values. The
/// later nodes lose their boundary; the carrier itself does not lose its kind.
pub(super) fn suppress_joined_code_carrier_losses(w: &mut Writer<'_>, root: V<'_>) {
    if !w.sp.losses.iter().any(|loss| {
        loss.code == "structure-unspellable"
            && loss.message == "Carve source cannot spell a code node here"
    }) {
        return;
    }
    let mut carriers = AddrSet::default();
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        super::node::for_each_slot(parent, false, &mut |slot, _, _| {
            let nodes: Vec<_> = slot.iter().collect();
            for (at, pair) in nodes.windows(2).enumerate() {
                let [first, second] = pair else { continue };
                if at > 0 && joins_next_code(&nodes, at - 1) {
                    continue;
                }
                if !joins_next_code(&nodes, at) {
                    continue;
                }
                if !nodes
                    .iter()
                    .skip(at)
                    .take_while(|node| kind(**node) == NodeKind::Code)
                    .any(|node| !text(*node).is_empty())
                {
                    continue;
                }
                if !w.sp.lost.contains(&id(*second)) {
                    continue;
                }
                carriers.insert(id(*first));
            }
            pending.extend(nodes);
        });
    }
    if carriers.is_empty() {
        return;
    }
    w.sp.losses.retain(|loss| {
        loss.code != "structure-unspellable"
            || !loss.node.is_some_and(|node| carriers.contains(&node))
    });
    for carrier in carriers {
        w.sp.lost.remove(&carrier);
    }
}

fn part_end(w: &mut Writer<'_>, nodes: &[N<'_>], at: usize) -> usize {
    if !joins_next_code(nodes, at) {
        return at + 1;
    }
    let mut end = at + 1;
    while joins_next_code(nodes, end - 1) {
        if let Some(&n) = nodes.get(end) {
            lose(w, n, None);
        }
        end += 1;
    }
    end
}

/// C2-W-112: code spans with nothing between them are written as one span.
fn code_run(nodes: &[N<'_>], from: usize, end: usize) -> String {
    let mut value = String::new();
    for n in nodes.get(from..end).unwrap_or(&[]) {
        if kind(n) == NodeKind::Code {
            value.push_str(text(n));
        }
    }
    let last = nodes
        .get(end.saturating_sub(1))
        .map_or(String::new(), |n| plain_block(*n));
    code_span(&value) + &last
}

fn unspelled_space(w: &mut Writer<'_>, node: V<'_>) -> String {
    lose(w, node, None);
    "\u{a0}".into()
}

fn write_part_into<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    (at, end): (usize, usize),
    flags: u32,
    out: &mut String,
) {
    let Some(&node) = nodes.get(at) else {
        return;
    };
    let next = nodes.get(at + 1).copied();
    if kind(node) == NodeKind::NonBreakingSpace && super::node::is(next, NodeKind::SoftBreak) {
        out.push_str(&unspelled_space(w, node));
        return;
    }
    // C2-W-117, C2-W-124: two line endings make a blank line, so each soft break behind a break is lost.
    if kind(node) == NodeKind::SoftBreak
        && super::node::is_break(at.checked_sub(1).and_then(|i| nodes.get(i)).copied())
    {
        lose(w, node, None);
    }
    let start = out.len();
    if end > at + 1 {
        out.push_str(&code_run(nodes, at, end));
    } else {
        write_inline_into(w, node, flags, out);
    }
    // C2-W-022: no space or tab of text stands at the end of a line.
    if kind(node) == NodeKind::Text && super::node::is(next, NodeKind::SoftBreak) {
        let kept = trim_end(out.get(start..).unwrap_or("")).len();
        out.truncate(start + kept);
    }
}

/// C2-W-069: a bare mark glued to the same mark before it makes one run, so the node is braced.
fn glued_part_into<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    (at, end): (usize, usize),
    flags: u32,
    before: Option<char>,
    out: &mut String,
) {
    let Some(&node) = nodes.get(at) else {
        return;
    };
    let mark = match kind(node) {
        NodeKind::Emphasis => Some('/'),
        NodeKind::Strong => Some('*'),
        _ => None,
    };
    if let Some(m) = mark {
        mark_form(w, node, m, nodes.get(end).copied(), before);
    }
    let start = out.len();
    write_part_into(w, nodes, (at, end), flags, out);
    let part = out.get(start..).unwrap_or("");
    if mark.is_none() || part.is_empty() {
        return;
    }
    let strict = w.strict_pairs
        && !w.is_lost(node)
        && cannot_pair(part, mark, before, nodes.get(end).copied());
    if part.chars().next() != before && !strict {
        return;
    }
    out.truncate(start);
    // A strict pass is a one-off, so only a form the glue alone asked for is decided again (carve#6420).
    if !strict && w.form(node) == 0 {
        w.glued.insert(id(node));
    }
    w.brace(node);
    write_part_into(w, nodes, (at, end), flags, out);
}

/// C2-W-069: the braced form of an emphasis or strong `node` whose bare mark cannot pair where it stands.
fn mark_form(
    w: &mut Writer<'_>,
    node: N<'_>,
    mark: char,
    next: Option<N<'_>>,
    before: Option<char>,
) {
    let touches_closer = plain_block(node).is_empty();
    let next_text = next.filter(|n| kind(*n) == NodeKind::Text).map(text);
    if touches_closer && next_text.is_some_and(|t| t.starts_with(mark)) {
        w.brace(node);
    // C2-I-047, C2-I-048: behind a word character a bare mark cannot open, and before one it cannot close. That
    // depends on the neighbors as written, so each write decides it again, as for a glued mark.
    } else if (before.is_some_and(crate::chars::is_word)
        || (touches_closer
            && next_text
                .and_then(|t| t.chars().next())
                .is_some_and(|ch| crate::chars::is_word(ch) || crate::chars::is_joining(ch))))
        && w.form(node) == 0
    {
        w.glued.insert(id(node));
        w.brace(node);
    }
}

/// C2-W-069: a bare pair whose opener cannot open or whose closer cannot close at its neighbors
/// (C2-I-047, C2-I-048). A character before the opener that an escape could join is left to the repair.
fn cannot_pair(part: &str, mark: Option<char>, before: Option<char>, next: Option<N<'_>>) -> bool {
    let Some(content) = mark
        .and_then(|m| part.strip_prefix(m)?.strip_suffix(m))
        .filter(|content| !content.is_empty())
    else {
        return false;
    };
    if before.is_some_and(|b| "\\!^$`{".contains(b)) {
        return false;
    }
    let space = |c: Option<char>| c.is_none_or(crate::chars::is_flank_space);
    let after = next
        .filter(|n| kind(*n) == NodeKind::Text)
        .and_then(|n| text(n).chars().next());
    before.is_some_and(crate::chars::is_word)
        || space(content.chars().next())
        || space(content.chars().last())
        || after.is_some_and(crate::chars::is_word)
}

/// C2-I-102: in a hard-break block a line ending alone at the start of a line is a blank line.
pub fn line_start_break(node: V<'_>, line_start: bool) -> Option<&'static str> {
    (kind(node) == NodeKind::HardBreak && line_start).then_some("\\\n")
}

fn unclosed_braces(value: &str) -> Vec<usize> {
    let b = value.as_bytes();
    let mut open: Vec<(u8, usize)> = Vec::new();
    let mut at = 0;
    while at + 1 < b.len() {
        let c = b.get(at).copied().unwrap_or(0);
        let n = b.get(at + 1).copied().unwrap_or(0);
        if c == b'\\' && n.is_ascii_punctuation() {
            at += 2;
            continue;
        }
        if c == b'{' && b"*/-=".contains(&n) {
            open.push((n, at));
        } else if n == b'}' && open.last().is_some_and(|o| o.0 == c) {
            open.pop();
        }
        at += 1;
    }
    open.into_iter().map(|o| o.1).collect()
}

fn brace_before_comment_closer(
    w: &mut Writer<'_>,
    node: V<'_>,
    comment: Option<V<'_>>,
    after: Option<V<'_>>,
    flags: u32,
) {
    let Some(comment) = comment else { return };
    if kind(comment) != NodeKind::Comment
        || s(comment, "form") != Some("line")
        || after.is_some()
        || flags & (IN_NOTE | IN_BRACKET) == 0
    {
        return;
    }
    for at in unclosed_braces(text(node)) {
        w.add_escape(node, at);
    }
}

fn span_closing_bracket(w: &mut Writer<'_>, node: V<'_>, before: Option<V<'_>>) {
    let Some(before) = before else { return };
    if !matches!(kind(before), NodeKind::Strong | NodeKind::Emphasis) || !text(node).contains(']') {
        return;
    }
    let opens = children(before).iter().any(|c| {
        if kind(c) != NodeKind::Text {
            return false;
        }
        let v = text(c);
        v.strip_prefix("^[").is_some_and(|rest| {
            rest.find('[')
                .is_some_and(|open| rest.get(..open).is_some_and(|r| !r.contains(']')))
        })
    });
    if !opens {
        return;
    }
    if let Some(closing) = text(node).find(']')
        && !w.escapes_of(node).contains(&closing)
    {
        w.add_escape(node, closing);
    }
}

/// C2-W-069, C2-I-055: a text `{` glued to a bare opener, or to the bare closer of the pair around it, would read
/// as a braced opener, so it takes a backslash. A pair that the text behind it braces leaves the brace alone.
fn brace_beside_pair(
    w: &mut Writer<'_>,
    node: V<'_>,
    next: Option<V<'_>>,
    after: Option<V<'_>>,
    at_end: bool,
    flags: u32,
) {
    let value = text(node);
    if !value.ends_with('{') {
        return;
    }
    let paired_next = match next.map(ty) {
        Some("strong") => {
            next.is_some_and(|n| !braced_pair(w, n, flags, 2, IN_STRONG)) && !braced_by(after, '*')
        }
        Some("emphasis") => {
            next.is_some_and(|n| !braced_pair(w, n, flags, 1, IN_EMPHASIS))
                && !braced_by(after, '/')
        }
        _ => false,
    };
    if paired_next || (at_end && flags & AT_PAIRED_END != 0) {
        w.add_escape(node, value.len() - 1);
    }
}

fn braced_by(after: Option<V<'_>>, mark: char) -> bool {
    after.is_some_and(|n| {
        kind(n) == NodeKind::Text
            && (text(n).starts_with(mark)
                || text(n).chars().next().is_some_and(crate::chars::is_word))
    })
}

/// C2-W-097: a backslash that ends a text is written as two where what follows
/// it is ASCII punctuation, a space or the end of a line.
fn double_last_backslash<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    nodes: &[N<'t>],
    next: usize,
    flags: u32,
) {
    let value = text(node);
    if !value.ends_with('\\') {
        return;
    }
    let last = value.len() - 1;
    if w.escapes_of(node).last() == Some(&last) {
        return;
    }
    if let Some(&after) = nodes.get(next)
        && !matches!(kind(after), NodeKind::SoftBreak | NodeKind::HardBreak)
    {
        let end = part_end(w, nodes, next);
        let mut spelled = String::new();
        write_part_into(w, nodes, (next, end), flags, &mut spelled);
        let first = spelled.bytes().next();
        if first.is_some_and(|c| c != b' ' && !c.is_ascii_punctuation()) {
            return;
        }
    }
    w.sp.escapes.entry(id(node)).or_default().push(last);
}

/// C2-W-125 case nine: a braced opener whose content of one plain text reads as the key of a valid attribute block takes
/// the backslash on the `=` behind the key characters, as the rounds would place it.
fn escape_braced_key(w: &mut Writer<'_>, node: V<'_>) {
    if !w.seed_cases {
        return;
    }
    let mark = match kind(node) {
        NodeKind::Underline => '_',
        NodeKind::Delete => '-',
        _ => return,
    };
    let kids = children(node);
    let Some(first) = kids
        .first()
        .filter(|f| kids.len() == 1 && kind(f) == NodeKind::Text)
    else {
        return;
    };
    let value = text(first);
    let b = value.as_bytes();
    let Some(at) = b.iter().position(|&x| !crate::attr::name_char(x)) else {
        return;
    };
    let inert = |x: &u8| x.is_ascii_alphanumeric() || b"-=. ".contains(x);
    if b.get(at) != Some(&b'=')
        || !b.iter().all(inert)
        || value.contains("--")
        || !w.escapes_of(first).is_empty()
    {
        return;
    }
    if crate::attr::parse_block(&format!("{{{mark}{value}{mark}}}"), 0).is_some() {
        w.add_escape(first, at);
    }
}

/// C2-W-125 case six: a backtick of text glued behind a span lengthens its closing run.
fn escape_glued_backtick(w: &mut Writer<'_>, node: V<'_>, before: Option<V<'_>>) {
    let Some(before) = before else { return };
    if !text(node).starts_with('`')
        || has(before, "attrs")
        || !matches!(
            kind(before),
            NodeKind::Code | NodeKind::LiteralInline | NodeKind::Math
        )
    {
        return;
    }
    if w.escapes_of(node).first() != Some(&0) {
        w.add_escape(node, 0);
    }
}

/// A strong `*[x]:` that starts its block's first line would read as an abbreviation definition; on a later line
/// it continues the paragraph and stays bare, as in carve-js.
fn escape_definition_like_strong(w: &mut Writer<'_>, node: V<'_>, block_start: bool) {
    if !block_start || ty(node) != "strong" || w.lead.as_deref() != Some("") {
        return;
    }
    let kids = children(node);
    let Some(first) = kids
        .first()
        .filter(|first| kids.len() == 1 && ty(*first) == "text")
    else {
        return;
    };
    let value = text(first);
    if value.starts_with('[')
        && value.find(']').is_some_and(|end| {
            value
                .get(end + 1..)
                .is_some_and(|tail| tail.starts_with(':'))
        })
    {
        w.add_escape(first, 0);
    }
}

fn place_escapes<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    at: usize,
    end: usize,
    flags: u32,
    after_bang: bool,
    block_start: bool,
) {
    let Some(&node) = nodes.get(at) else { return };
    escape_definition_like_strong(w, node, block_start);
    if kind(node) == NodeKind::Text {
        double_last_backslash(w, node, nodes, end, flags);
        escape_glued_backtick(
            w,
            node,
            at.checked_sub(1).and_then(|i| nodes.get(i)).copied(),
        );
        brace_before_comment_closer(
            w,
            node,
            nodes.get(end).copied(),
            nodes.get(end + 1).copied(),
            flags,
        );
        span_closing_bracket(
            w,
            node,
            at.checked_sub(1).and_then(|i| nodes.get(i)).copied(),
        );
        brace_beside_pair(
            w,
            node,
            nodes.get(end).copied(),
            nodes.get(end + 1).copied(),
            end == nodes.len(),
            flags,
        );
    }
    escape_braced_key(w, node);
    // Behind an unescaped `!` the bracket reads as span text whatever the caret starts.
    if kind(node) == NodeKind::Span && !after_bang {
        escape_leading_caret(w, children(node), flags);
    }
}

/// C2-I-036: the atoms that are no host of an attribute block.
pub const NO_HOSTS: [NodeKind; 8] = [
    NodeKind::Mention,
    NodeKind::Tag,
    NodeKind::Xref,
    NodeKind::Comment,
    NodeKind::RawInline,
    NodeKind::SmartPunctuation,
    NodeKind::SoftBreak,
    NodeKind::HardBreak,
];

/// C2-W-117: reports the attributes of an atom in [`NO_HOSTS`], which every path that writes the atom leaves out.
pub fn lose_atom_attributes<'t>(w: &mut Writer<'t>, node: N<'t>) {
    let field = ["attrs", "lang", "dir"]
        .into_iter()
        .find(|f| node.get(f).is_some());
    if let Some(field) = field {
        w.atom_attr_nodes.insert(id(node));
        lose(w, node, Some(field));
    }
}

/// Writes one node without placing escapes: the escapes a list places for its end would land in the writer.
pub fn write_inline<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> String {
    let mut out = String::new();
    write_inline_into(w, node, flags, &mut out);
    out
}

pub fn write_inlines<'t>(w: &mut Writer<'t>, nodes: &[N<'t>], flags: u32) -> String {
    #[cfg(test)]
    super::INLINE_BUFFERS.with(|c| c.set(c.get() + 1));
    let mut out = String::new();
    write_inlines_into(w, nodes, flags, &mut out);
    out
}

fn write_inlines_into<'t>(w: &mut Writer<'t>, nodes: &[N<'t>], flags: u32, out: &mut String) {
    let base = out.len();
    let mut line_start = true;
    let mut last: Option<char> = None;
    let mut at = 0;
    while at < nodes.len() {
        let Some(&node) = nodes.get(at) else { break };
        // C2-I-023: a line comment starts at the start of a line or after whitespace.
        if kind(node) == NodeKind::Comment && s(node, "form") != Some("braced") && !line_start {
            out.push(' ');
            last = Some(' ');
        }
        // C2-L-021: a fragment of a continuation row starts at this node.
        if wraps_at(w, node, flags) {
            fragment_start(out, base);
            line_start = true;
            last = Some('\n');
        }
        let end = part_end(w, nodes, at);
        let after_bang = last == Some('!')
            && !out
                .get(base..out.len().saturating_sub(1))
                .is_some_and(|o| o.ends_with('\\'));
        let block_start = out.is_empty() && flags & INLINE_CONTAINERS == 0;
        place_escapes(w, nodes, at, end, flags, after_bang, block_start);
        let start = out.len();
        inline_part_into(w, nodes, (at, end), flags, (line_start, last), out);
        after_line_end(out, start, flags, last);
        let part = out.get(start..).unwrap_or("");
        if let Some(c) = part.chars().last() {
            last = Some(c);
        }
        line_start = last == Some('\n') || (line_start && part.is_empty());
        at = end;
    }
}

/// C2-L-021: the joining space before a fragment is the line break; a hard break before it already ended the line.
fn fragment_start(out: &mut String, base: usize) {
    if out.len() > base && out.ends_with(' ') {
        out.pop();
    }
    if out.len() == base || !out.ends_with('\n') {
        out.push('\n');
    }
}

/// The same for a wrap inside a text node: in a cell its line break follows the line ending of a hard break.
fn after_line_end(out: &mut String, start: usize, flags: u32, last: Option<char>) {
    if flags & IN_CELL != 0
        && last == Some('\n')
        && out.get(start..).is_some_and(|p| p.starts_with('\n'))
    {
        out.remove(start);
    }
}

fn wraps_at(w: &Writer<'_>, node: V<'_>, flags: u32) -> bool {
    flags & IN_CELL != 0
        && w.wrap_starts
            .as_ref()
            .is_some_and(|s| s.contains(&id(node)))
}

fn inline_part_into<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    (at, end): (usize, usize),
    flags: u32,
    (line_start, last): (bool, Option<char>),
    out: &mut String,
) {
    let Some(&node) = nodes.get(at) else {
        return;
    };
    if let Some(b) = line_start_break(node, line_start) {
        lose_atom_attributes(w, node);
        out.push_str(b);
    } else if kind(node) == NodeKind::HardBreak
        && flags & BARE_BREAKS != 0
        && matches!(last, Some(' ' | '\t'))
    {
        lose_atom_attributes(w, node);
        out.push_str("\\\n");
    } else {
        glued_part_into(w, nodes, (at, end), flags, last, out);
    }
}

/// The source of the content of a text leaf: no space or tab of text stands at its end (C2-W-022).
pub fn write_content<'t>(w: &mut Writer<'t>, nodes: &[N<'t>], flags: u32) -> String {
    let Some(&last) = nodes.last() else {
        return String::new();
    };
    if kind(last) == NodeKind::NonBreakingSpace {
        let head = write_inlines(w, nodes.get(..nodes.len() - 1).unwrap_or(&[]), flags);
        return head + &unspelled_space(w, last);
    }
    let out = write_inlines(w, nodes, flags);
    if kind(last) == NodeKind::Text {
        return trim_end(&out).to_string();
    }
    if kind(last) != NodeKind::HardBreak || !out.ends_with('\n') {
        return out;
    }
    let b = out.as_bytes();
    let before = b.len().checked_sub(3).and_then(|i| b.get(i)).copied();
    let spelled =
        out.ends_with("\\\n") && (out.len() == 2 || matches!(before, Some(b'\n' | b' ' | b'\t')));
    let trimmed = out.get(..out.len() - 1).unwrap_or("");
    if flags & BARE_BREAKS != 0 && !spelled {
        format!("{trimmed}\\")
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod fold_tests {
    use super::folds_to;
    use crate::chars::fold_label;

    #[test]
    fn folds_to_agrees_with_fold_label() {
        let texts = [
            "",
            " ",
            "a",
            " a",
            "a ",
            "a  b",
            "a\tb",
            "a\n b",
            "  a \n\t b  ",
            "ä b",
            "a\u{a0}b",
            "ab",
            "a b c",
        ];
        for text in texts {
            for key in texts {
                assert_eq!(
                    folds_to(text, key),
                    fold_label(text) == key,
                    "{text:?} {key:?}"
                );
            }
        }
    }
}
