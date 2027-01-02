//! The inline nodes as Carve source (C2-W-069 to C2-W-080, C2-W-116). A line
//! break of the content is a line feed in the string; the block that holds the
//! content places the lines.

use super::attrs::{BlockParts, brace_block, plain_block, quoted_ticks};
use super::code_value::{code_value, run_value};
use super::node::{N, attrs, children, has, id, s, text, written_inlines};
use super::state::{Writer, lose, lose_to_fallback, trim_end};
use crate::ast::NodeKind;
use crate::block::line::Cursor;
use crate::block::shapes::{MarkerKind, div_opener, list_marker};
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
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
/// C2-A-068: the class of the div makes each line end a hard break, so a break behind a line comment needs no backslash,
/// which the comment would take.
pub const CLASS_BREAKS: u32 = 512;
/// C2-B-169: a cell of a row that a pipe in a comment splits; each such pipe is escaped.
pub const PIPED_CELL: u32 = 1024;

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
        } else if code == byte::LBRACE {
            c.brace = true;
        } else if code == byte::RBRACE {
            c.brace = false;
        } else if c.brace && grammar::QUOTES.has(code) {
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
        || (flags & IN_CELL != 0
            && code == byte::PIPE
            && !quoted_pipe_already_escaped(value, at, c))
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

fn text_into(w: &Writer<'_>, node: V<'_>, flags: u32, out: &mut String) {
    let value = text(node);
    let points = if flags & IN_CELL == 0 {
        None
    } else {
        w.wrap_points.as_ref().and_then(|p| p.get(&id(node)))
    };
    if points.is_none()
        && !w.has_escapes(node)
        && !value.contains('\\')
        && (flags & IN_CELL == 0 || !value.contains(ch::PIPE))
    {
        out.push_str(value);
        return;
    }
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
    if let Some(&k) = w.below.kinds.get(&id(node)) {
        return k;
    }
    let mut kinds = 0;
    // C2-W-070: where the fallback of an extension is written, its nodes count.
    let content = edges::written_fallback(w, node).unwrap_or_else(|| children(node));
    for c in content {
        // C2-W-117: a pair without content writes no mark.
        if holds_nothing(c) {
            continue;
        }
        match kind(c) {
            NodeKind::Emphasis => kinds |= 1,
            NodeKind::Strong => kinds |= 2,
            _ => {}
        }
        if has(c, "children") || has(c, "fallback") {
            kinds |= kinds_below(w, c);
        }
    }
    w.below.kinds.insert(id(node), kinds);
    kinds
}

pub fn braced_pair(w: &mut Writer<'_>, node: V<'_>, flags: u32, bit: u8, inside: u32) -> bool {
    let mark = if bit == 2 { ch::STRONG } else { ch::EMPHASIS };
    if !w.pair_forms.braces.is_empty()
        && let Some(&braced) = w.pair_forms.braces.get(&id(node))
    {
        if braced {
            w.braced_anyway.insert(id(node));
        } else {
            w.braced_anyway.remove(&id(node));
        }
        return braced;
    }
    let anyway = flags & inside != 0
        || edges::plain_pair(node, mark).unwrap_or_else(|| {
            kinds_below(w, node) & bit != 0
                || edge_comment(node)
                || lone_nested_mark(node, mark)
                || nested_combined_run(node, mark)
                || braced_by_content(w, node, mark)
                || parent_mark_at_edge(node, flags, mark)
                || nested_pairing_mark(w, node, mark)
        });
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
        ch::EMPHASIS if flags & IN_STRONG != 0 => ch::STRONG,
        ch::STRONG if flags & IN_EMPHASIS != 0 => ch::EMPHASIS,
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

mod pairing;
use pairing::braced_by_content;
use pairing::{lone_nested_mark, nested_combined_run, nested_pairing_mark};

pub fn refs(nodes: Arr<'_>) -> Vec<V<'_>> {
    nodes.iter().collect()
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
        if b == byte::TICK {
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
    out.extend(std::iter::repeat_n(ch::TICK, length));
    if value.starts_with(ch::TICK) {
        out.push(' ');
    }
    out.push_str(value);
    if value.ends_with(ch::TICK) {
        out.push(' ');
    }
    out.extend(std::iter::repeat_n(ch::TICK, length));
    out
}

/// C2-W-077: a space and a backtick at either end lose that space on read-back (C2-I-016).
fn unspellable_code(value: &str) -> bool {
    value.starts_with(" `") || value.ends_with("` ")
}

fn span_value(w: &mut Writer<'_>, node: V<'_>, flags: u32) -> String {
    let value = if kind(node) == NodeKind::Code {
        code_value(w, node)
    } else {
        text(node).into()
    };
    let spelled = cell_value(w, node, &value, flags);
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
        if b == byte::LPAREN {
            open.push(at);
        } else if b == byte::RPAREN && open.pop().is_none() {
            unmatched.insert(at);
        }
    }
    unmatched.extend(open);
    let mut out = String::with_capacity(value.len());
    for (at, c) in value.char_indices() {
        let next = bytes.get(at + 1).copied().unwrap_or(byte::RPAREN);
        if unmatched.contains(&at)
            || (c == '\\' && (b"()\\".contains(&next) || (pipes && next == byte::PIPE)))
            || (pipes && c == ch::PIPE)
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn escape_pipes(value: &str) -> String {
    value.replace(ch::PIPE, "\\|")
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
    let lead = grammar::label_padding(key, &grammar::REFERENCE_PADDING);
    format!("[{lead}{}]", label_text(&label))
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

/// C2-I-079: a collapsed or shortcut reference whose key, its content, starts with a caret.
pub fn key_is_content(node: V<'_>) -> bool {
    grammar::content_label(node) && s(node, "key").is_some_and(|k| k.starts_with(ch::CARET))
}

/// Whether the text of the link `node` is a caret that reads as no footnote key bare: the caret alone or before a
/// space (C2-W-125 case eight).
#[cfg(test)]
pub fn leading_caret(node: V<'_>) -> bool {
    let kids = children(node);
    kids.first().is_some_and(|f| {
        kind(f) == NodeKind::Text
            && text(f)
                .strip_prefix(ch::CARET)
                .is_some_and(|rest| match rest.chars().next() {
                    None => kids.len() == 1,
                    Some(c) => c.is_whitespace(),
                })
    })
}

/// C2-W-088, C2-I-089: whether the leading caret of the pair stays bare. The first one Stage B meets in a group looks
/// for the pairs behind a text `^[`, and leaves them bare where all of them form there for certain.
fn stays_bare<'t>(w: &mut Writer<'t>, pair: N<'t>) -> bool {
    if let Some(group) = w.notes.group.take() {
        w.notes.pairs = super::note_pairs::pairs_behind_note(group);
        let certain = |(pair, _): &(N<'t>, N<'t>)| super::check::forms_in_pending_note(w, *pair);
        if w.notes.pairs.iter().all(certain) {
            w.notes
                .bare
                .extend(w.notes.pairs.iter().map(|(pair, _)| id(*pair)));
        }
    }
    w.notes.bare.contains(&id(pair))
}

/// C2-W-125 case five: an unescaped leading caret of link or span text reads as a footnote reference.
fn escape_leading_caret(w: &mut Writer<'_>, pair: N<'_>, flags: u32) {
    if flags & IN_NOTE != 0 {
        return;
    }
    if let Some(first) = super::note_pairs::leading_caret_text(pair)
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
                    if ch == byte::LBRACKET {
                        scan.open.push(BracketPlace::Text(node, at));
                        scan.size += 1;
                    } else if ch == byte::RBRACKET {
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
pub(super) fn escape_lone_link_brackets<'t>(w: &mut Writer<'t>, link: N<'t>) {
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
    if w.origin == super::Origin::Supplied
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
    if super::note_pairs::leading_caret_text(node).is_some() && !key_is_content(node) {
        // C2-W-125 case eight: the caret behind a text note whose closers took the backslash stays bare.
        if !w.notes.case_eight.contains(&id(node)) && !stays_bare(w, node) {
            escape_leading_caret(w, node, flags);
        }
    }
    w.saw_link = true;
    lose_broken_title(w, node);
    if w.link_bracket_fallback {
        escape_lone_link_brackets(w, node);
    }
    let content = write_inlines(w, &refs(children(node)), flags | IN_BRACKET);
    let mut out = collapsed_content(w, node, content, flags);
    out.insert(0, ch::LBRACKET);
    out.push(ch::RBRACKET);
    out.push_str(&target(node, s(node, "href").unwrap_or(""), flags));
    out
}

mod backslash;
pub(super) mod collapsed;
mod content_end;
mod edges;
pub(super) use edges::{
    code_behind, empty_wrapper, fallback, holds_nothing, invisible_text, lose_extensions_below,
    lose_left_out, placed_form, source_form, text_suffix, writes_nothing,
};
mod image;
pub(super) use image::OtherAlt;
mod line_comment;
mod line_end;
mod note_place;
mod place;
use backslash::TrailingBackslash;
pub(super) use collapsed::{CollapsedCandidates, CollapsedForms};
use collapsed::{collapsed_alt, collapsed_content, is_label_space};
pub(super) use content_end::{
    bare_content, is_blank_content, is_blank_text, line_nodes, without_breaks_around,
    without_end_breaks, write_content, write_title, writes_no_content,
};
use line_comment::{
    cell_comment, ends_with_fold, is_behind_comment, open_line_comment, placed_break,
};
pub(super) use line_comment::{
    is_line_comment, line_comment_text, space_before_closer, write_cell_inlines, write_enclosed,
};
use line_end::{enter_unmarked, line_end_space, trim_line_ends};
pub(super) use line_end::{report_line_ends, with_read_line_ends};
pub(super) use place::{
    LeafLines, Sources, content as unmarked_content, written_breaks, written_slots,
};

/// The end of the code span, braced comment, autolink or cross-reference that opens at `at` of `text` (C2-I-005):
/// `Some(0)` if none opens, `None` if a code span or comment has no closer.
fn atom_end(text: &str, at: usize) -> Option<usize> {
    let alt = text.as_bytes();
    let ch = alt.get(at).copied();
    if ch == Some(byte::ANGLE) {
        return Some(match crate::inline::angle(text, at) {
            Some(
                crate::inline::Angle::Xref { end, .. } | crate::inline::Angle::Autolink { end, .. },
            ) => end,
            None => 0,
        });
    }
    if ch == Some(byte::LBRACE)
        && let Some(&mark) = alt.get(at + 1).filter(|&&m| grammar::COMMENT_MARKS.has(m))
    {
        let tail = alt.get(at + 2..).unwrap_or(&[]);
        return tail
            .windows(2)
            .position(|w| w.first() == Some(&mark) && w.get(1) == Some(&byte::RBRACE))
            .map(|p| at + 2 + p + 2);
    }
    if ch != Some(byte::TICK) || (at > 0 && alt.get(at - 1) == Some(&byte::TICK)) {
        return Some(0);
    }
    grammar::code_span_end(alt, at).ok()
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
                while alt.get(at) == Some(&byte::TICK) && alt.get(at + 1) == Some(&byte::TICK) {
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
        } else if ch == byte::LBRACKET {
            open.push(at);
        } else if ch != byte::RBRACKET {
        } else if at >= 2 && alt.get(at - 1) == Some(&byte::CARET) && open.last() == Some(&(at - 2))
        {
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
        if c == byte::LPAREN {
            level += 1;
        } else if c == byte::RPAREN {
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
    (alt.get(q) == Some(&byte::RPAREN)).then_some(q + 1)
}

/// Closes the pair `opener` at `at` and returns the offset the scan goes on from: a link tail glued to it is an atom.
fn close_bracket(
    alt: &[u8],
    opener: usize,
    at: usize,
    notes: &mut Vec<usize>,
    raw: &[bool],
) -> usize {
    if alt.get(opener + 1) == Some(&byte::CARET) {
        notes.push(at);
        return at;
    }
    if alt.get(at + 1) != Some(&byte::LPAREN) || raw.get(at + 1) == Some(&true) {
        return at;
    }
    tail_end(alt, at + 1).map_or(at, |end| end - 1)
}

/// The spellings of an alt text that [`alt_source`] can write.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AltForm {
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
                .filter(|&(at, &c)| raw.get(at) != Some(&true) && grammar::is_bracket(c))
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
                MarkerKind::Ordered { .. } => grammar::alphanumeric_prefix(line),
            };
            lone.insert(start + delimiter);
        }
        start += line.len() + 1;
    }
}

fn alt_fence_line(alt: &str, start: usize, line: &str) -> bool {
    if line.starts_with(grammar::COMMENT_FENCE.prefix) {
        return true;
    }
    if !line.starts_with(grammar::DIV_FENCE.prefix) {
        return false;
    }
    if start + line.len() == alt.len() {
        return div_opener(&Cursor::new(&format!("{line}]"), 0)).is_some();
    }
    div_opener(&Cursor::new(line, 0)).is_some()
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

fn comment_node(w: &mut Writer<'_>, node: V<'_>, flags: u32) -> String {
    let value = cell_comment(w, node, flags);
    // C2-W-005, C2-A-074: where a padded line reads as a block opener, the value stands glued to the marks.
    let glued = w.form(node) > 0 && !value.starts_with(' ') && !value.ends_with(' ');
    if s(node, "form") == Some("braced") {
        return if glued {
            format!("{{%{value}%}}")
        } else {
            braced_comment(&value)
        };
    }
    open_line_comment(w, node, &value)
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
    let mut place = std::mem::take(&mut w.sources.list_start);
    for pair in super::node::list(node, "pairs").unwrap_or_else(Arr::empty) {
        w.sources.list_start = place;
        let base = write_inlines(
            w,
            &refs(super::node::list(pair, "base").unwrap_or_else(Arr::empty)),
            flags,
        );
        w.sources.list_start = w.sources.list_end.marked('(');
        let annotation = write_inlines(
            w,
            &refs(super::node::list(pair, "annotation").unwrap_or_else(Arr::empty)),
            flags,
        );
        out.push_str(&base);
        out.push('(');
        out.push_str(&annotation);
        out.push(')');
        place = w.sources.list_end.marked(')');
    }
    w.sources.list_end = place;
    out
}

/// C2-A-175: remember the origin of text written through a lost wrapper.
fn mark_lost_content(w: &mut Writer<'_>, node: N<'_>) {
    let written = super::node::list(node, "fallback")
        .map_or_else(|| written_inlines(node), |content| content.iter().collect());
    for child in written {
        if kind(child) == NodeKind::Text {
            w.lost_content.insert(id(child), kind(node));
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
    if let Some(form) = edges::inline_source(w, node) {
        return placed_form(form, flags & IN_CELL != 0);
    }
    lose_to_fallback(w, node);
    mark_lost_content(w, node);
    let kids = super::node::list(node, "fallback").unwrap_or_else(|| children(node));
    write_inlines(w, &refs(kids), flags)
}

fn own<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    Some(match kind(node) {
        NodeKind::SoftBreak => "\n".into(),
        NodeKind::HardBreak => if flags & BARE_BREAKS != 0 {
            w.notes.bare_breaks.insert(id(node));
            "\n"
        } else {
            "\\\n"
        }
        .into(),
        NodeKind::CriticComment => format!("{{#{}#}}", cell_comment(w, node, flags)),
        NodeKind::Span => format!("[{}]", write_inlines(w, &refs(children(node)), flags)),
        _ => return own_links(w, node, flags),
    })
}

fn own_links<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32) -> Option<String> {
    Some(match kind(node) {
        NodeKind::Link => link_node(w, node, flags),
        NodeKind::Image => image::image_node(w, node, flags),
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
    if w.inline_spellings.is_some() {
        keep_spelling(w, node, flags, out.get(start..).unwrap_or(""));
    }
}

#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn keep_spelling(w: &mut Writer<'_>, node: N<'_>, flags: u32, spelling: &str) {
    if let Some(spellings) = w.inline_spellings.as_mut()
        && w.spelling_ids.contains(&id(node))
    {
        spellings.insert((id(node), flags), spelling.to_string());
    }
}

fn write_node_into<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32, out: &mut String) {
    #[cfg(test)]
    super::INLINE_WRITES.with(|c| c.set(c.get() + 1));
    // Plain parsed text has no attribute suffix. Append it without constructing
    // a separate part or looking up its host fields through the generic view.
    if let V::Node(crate::ast::Node::Text(t)) = node
        && t.attrs.is_none()
        && t.lang.is_none()
        && t.dir.is_none()
    {
        text_into(w, node, flags, out);
        return;
    }
    let start = out.len();
    let spelled = own_into(w, node, flags & !AT_PAIRED_END, out);
    if !spelled {
        out.push_str(&children_only(w, node, flags));
    }
    // C2-X-049: the attributes of a lost extension belong to its loss, not to the fallback.
    if !spelled
        || matches!(kind(node), NodeKind::Ruby | NodeKind::CitationGroup)
        || (kind(node) == NodeKind::InlineExtension && edges::written_fallback(w, node).is_some())
        // C2-W-117: the attributes of a pair that is left out would be read at the node before it.
        || (out.len() == start && holds_nothing(node))
    {
        return;
    }
    append_inline_attributes(w, node, flags, out);
}

#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn append_inline_attributes<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32, out: &mut String) {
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
    let block = inline_attributes(node, flags);
    if kind(node) == NodeKind::Span && block.is_empty() {
        out.push_str("{}");
    } else {
        out.push_str(&block);
    }
}

fn inline_attributes(node: N<'_>, flags: u32) -> String {
    brace_block(
        node,
        &BlockParts {
            pipes: flags & IN_CELL != 0,
            ..BlockParts::default()
        },
    )
}

/// Delimited nodes write directly to the buffer. Other nodes use their own spelling.
fn own_into<'t>(w: &mut Writer<'t>, node: N<'t>, flags: u32, out: &mut String) -> bool {
    match kind(node) {
        NodeKind::Text => {
            text_into(w, node, flags, out);
            return true;
        }
        NodeKind::Emphasis => {
            return paired_into(w, node, flags, (ch::EMPHASIS, 1, IN_EMPHASIS), out);
        }
        NodeKind::Strong => return paired_into(w, node, flags, (ch::STRONG, 2, IN_STRONG), out),
        _ => {}
    }
    let Some(mark) = grammar::delimiter(kind(node)).map(char::from) else {
        let Some(part) = own(w, node, flags) else {
            return false;
        };
        out.push_str(&part);
        return true;
    };
    let c = children(node);
    if holds_nothing(node) {
        lose_left_out(w, node);
        return true;
    }
    out.push(ch::LBRACE);
    out.push(mark);
    write_kids_into(w, c, flags, out);
    out.push(mark);
    out.push(ch::RBRACE);
    true
}

fn write_kids_into<'t>(w: &mut Writer<'t>, kids: Arr<'t>, flags: u32, out: &mut String) {
    let mut list = w.kid_lists.pop().unwrap_or_default();
    list.extend(kids.iter());
    write_inlines_into(w, &list, flags, out);
    list.clear();
    w.kid_lists.push(list);
}

/// The bare or braced opener goes in once the content is written.
fn paired_into<'t>(
    w: &mut Writer<'t>,
    node: N<'t>,
    flags: u32,
    (mark, bit, inside): (char, u8, u32),
    out: &mut String,
) -> bool {
    let c = children(node);
    if holds_nothing(node) {
        lose_left_out(w, node);
        return true;
    }
    let start = out.len();
    let first_inner = w.pair_forms.mark();
    write_kids_into(w, c, flags | inside | AT_PAIRED_END, out);
    if let Some(sign) = w.pair_forms.sign(id(node)) {
        out.insert(start, sign);
        out.push(sign);
    }
    if braced_pair(w, node, flags, bit, inside) {
        out.insert(start, mark);
        out.insert(start, ch::LBRACE);
        out.push(mark);
        out.push(ch::RBRACE);
    } else {
        out.insert(start, mark);
        out.push(mark);
    }
    if w.authored.is_none()
        && let Some(spelling) = out.get(start..)
    {
        let losses = w.sp.losses.len();
        (w.pair_forms).note(node, (spelling, mark), first_inner, losses);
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
#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn code_run_into(
    w: &mut Writer<'_>,
    nodes: &[N<'_>],
    (from, end): (usize, usize),
    out: &mut String,
) {
    let run = nodes.get(from..end).unwrap_or(&[]);
    let spans = run.iter().filter(|n| kind(**n) == NodeKind::Code);
    let value: String = spans.map(|n| text(*n)).collect();
    let value = match run.first() {
        Some(first) => run_value(w, *first, &value),
        None => value,
    };
    let last = run.last().map_or(String::new(), |n| plain_block(*n));
    out.push_str(&code_span(&value));
    out.push_str(&last);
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
    if part_is_line_end(w, nodes, at, flags, out) {
        return;
    }
    let start = out.len();
    if end > at + 1 {
        code_run_into(w, nodes, (at, end), out);
    } else {
        write_inline_into(w, node, flags, out);
    }
    trim_before_break(w, nodes, at, start, out);
}

/// Writes the part as the end of a line, or makes the writer ready for its node.
#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn part_is_line_end<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    at: usize,
    flags: u32,
    out: &mut String,
) -> bool {
    if let Some(ended) = line_end_space(w, nodes, at, flags) {
        out.push_str(&ended);
        return true;
    }
    // C2-W-117, C2-W-124: two line endings make a blank line, so each soft break behind a break is lost.
    if let Some(&node) = nodes.get(at)
        && kind(node) == NodeKind::SoftBreak
        && follows_break(nodes, at)
    {
        lose(w, node, None);
    }
    enter_unmarked(w, nodes, at, flags);
    false
}

/// C2-W-022: no space or tab of text stands at the end of a line.
#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn trim_before_break(
    w: &mut Writer<'_>,
    nodes: &[N<'_>],
    at: usize,
    start: usize,
    out: &mut String,
) {
    if super::node::is(nodes.get(at + 1).copied(), NodeKind::SoftBreak)
        && nodes
            .get(at)
            .is_some_and(|&node| kind(node) == NodeKind::Text || ends_with_fold(w, node))
    {
        let kept = trim_end(out.get(start..).unwrap_or("")).len();
        out.truncate(start + kept);
    }
}

/// Whether `value` ends in a line feed, past the blanks that no line keeps.
fn ends_line(value: &str) -> bool {
    value.trim_end_matches([' ', '\t']).ends_with('\n')
}

/// Whether only texts of blanks, which the line does not keep (C2-W-151), stand between `nodes[at]` and a break before it.
fn follows_break(nodes: &[N<'_>], at: usize) -> bool {
    let before = nodes.get(..at).unwrap_or_default().iter().rev();
    let mut before = before.skip_while(|node| content_end::is_blank_text(**node));
    let Some(&before) = before.next() else {
        return false;
    };
    let behind = nodes.get(at + 1..).unwrap_or_default();
    super::node::is_break(Some(before))
        || (kind(before) == NodeKind::Text
            && ends_line(text(before))
            && behind.iter().any(|node| !writes_no_content(*node)))
}

/// C2-W-069: a bare mark glued to the same mark before it makes one run, so the node is braced.
fn glued_part_into<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    (at, end): (usize, usize),
    flags: u32,
    (before, seen): (Option<char>, Option<char>),
    out: &mut String,
) {
    let Some(&node) = nodes.get(at) else {
        return;
    };
    let (mark, after) = flank_part(w, nodes, (at, end), (before, seen));
    let start = out.len();
    let place = w.sources.list_start;
    write_part_into(w, nodes, (at, end), flags, out);
    if mark.is_none() || !takes_braces(w, node, (mark, before, after), start, out) {
        return;
    }
    w.sources.list_start = place;
    write_part_into(w, nodes, (at, end), flags, out);
}

/// Settles the forms that the neighbors of the part ask for. Returns its bare mark and the character behind it.
#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn flank_part<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    (at, end): (usize, usize),
    (before, seen): (Option<char>, Option<char>),
) -> (Option<char>, Option<char>) {
    let Some(&node) = nodes.get(at) else {
        return (None, None);
    };
    // paired_into emits no delimiter for an empty pair. Looking ahead
    // from every such node would scan a run of empty siblings repeatedly.
    let mark = grammar::bare_mark(kind(node)).filter(|_| !holds_nothing(node));
    let rest = nodes.get(end..).unwrap_or_default();
    let after = mark.and_then(|_| edges::following(w, rest));
    if let Some(m) = mark {
        mark_form(w, node, m, after, before);
        // C2-I-026: a braced comment counts as nothing, so the word character past it keeps the mark from pairing.
        let past = edges::past_comments(rest);
        let is_beside_comment = rest
            .first()
            .is_some_and(|node| edges::braced_comment(*node));
        if seen != before || is_beside_comment {
            let behind = past.first().and_then(|node| edges::behind_comment(*node));
            let after = match behind {
                Some(text) => text.chars().next(),
                None => edges::following(w, past),
            }
            .filter(|c| *c != m);
            mark_form(w, node, m, after, seen);
        }
    } else if matches!(
        kind(node),
        NodeKind::SmallCaps | NodeKind::InlineExtension | NodeKind::Ruby
    ) {
        edges::flank_wrapper(w, node, (before, seen), rest);
    }
    (mark, after)
}

/// Whether the part from `start` needs braces. It is then taken out again, to be written with them.
#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn takes_braces(
    w: &mut Writer<'_>,
    node: N<'_>,
    (mark, before, after): (Option<char>, Option<char>, Option<char>),
    start: usize,
    out: &mut String,
) -> bool {
    let part = out.get(start..).unwrap_or("");
    if part.is_empty() {
        return false;
    }
    let strict = w.strict_pairs && !w.is_lost(node) && cannot_pair(part, mark, before, after);
    if part.chars().next() != before && !strict {
        return false;
    }
    out.truncate(start);
    // A strict pass is a one-off, so only a form the glue alone asked for is decided again (carve#6420).
    if !strict && w.form(node) == 0 {
        w.glued.insert(id(node));
    }
    w.brace(node);
    true
}

/// C2-W-069: the braced form of an emphasis or strong `node` whose bare mark cannot pair where it stands.
fn mark_form(
    w: &mut Writer<'_>,
    node: N<'_>,
    mark: char,
    after: Option<char>,
    before: Option<char>,
) {
    let touches_closer = plain_block(node).is_empty();
    if touches_closer && after == Some(mark) {
        w.brace(node);
    // C2-I-047, C2-I-048: behind a word character a bare mark cannot open, and before one it cannot close. That
    // depends on the neighbors as written, so each write decides it again, as for a glued mark.
    } else if (before.is_some_and(crate::chars::is_word)
        || (touches_closer
            && after.is_some_and(|ch| crate::chars::is_word(ch) || crate::chars::is_joining(ch))))
        && w.form(node) == 0
    {
        w.glued.insert(id(node));
        w.brace(node);
    }
}

/// C2-W-069: a bare pair whose opener cannot open or whose closer cannot close at its neighbors
/// (C2-I-047, C2-I-048). A character before the opener that an escape could join is left to the repair.
fn cannot_pair(part: &str, mark: Option<char>, before: Option<char>, after: Option<char>) -> bool {
    let Some(content) = mark
        .and_then(|m| part.strip_prefix(m)?.strip_suffix(m))
        .filter(|content| !content.is_empty())
    else {
        return false;
    };
    if before.is_some_and(|c| c == ch::LBRACE || (c.is_ascii() && grammar::joins(c as u8))) {
        return false;
    }
    !grammar::can_open(before, content.chars().next())
        || !grammar::can_close(content.chars().next_back(), after)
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
        if c == byte::LBRACE && grammar::COMMENT_RESCUE.has(n) {
            open.push((n, at));
        } else if n == byte::RBRACE && open.last().is_some_and(|o| o.0 == c) {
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
    if !matches!(kind(before), NodeKind::Strong | NodeKind::Emphasis)
        || !text(node).contains(ch::RBRACKET)
    {
        return;
    }
    let opens = children(before).iter().any(|c| {
        if kind(c) != NodeKind::Text {
            return false;
        }
        let v = text(c);
        v.strip_prefix(grammar::INLINE_NOTE).is_some_and(|rest| {
            rest.find(ch::LBRACKET)
                .is_some_and(|open| rest.get(..open).is_some_and(|r| !r.contains(ch::RBRACKET)))
        })
    });
    if !opens {
        return;
    }
    if let Some(closing) = text(node).find(ch::RBRACKET)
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
    if !value.ends_with(ch::LBRACE) {
        return;
    }
    let paired_next = match next.map(kind) {
        Some(NodeKind::Strong) => {
            next.is_some_and(|n| !braced_pair(w, n, flags, 2, IN_STRONG))
                && !braced_by(after, ch::STRONG)
        }
        Some(NodeKind::Emphasis) => {
            next.is_some_and(|n| !braced_pair(w, n, flags, 1, IN_EMPHASIS))
                && !braced_by(after, ch::EMPHASIS)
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

/// C2-W-125 case nine: a braced opener whose content of one plain text reads as the key of a valid attribute block takes
/// the backslash on the `=` behind the key characters, as the rounds would place it.
fn escape_braced_key(w: &mut Writer<'_>, node: V<'_>) {
    if !w.seed_cases || !matches!(kind(node), NodeKind::Underline | NodeKind::Delete) {
        return;
    }
    let Some(mark) = grammar::delimiter(kind(node)).map(char::from) else {
        return;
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
    if b.get(at) != Some(&byte::ASSIGN)
        || !b.iter().all(inert)
        || value.contains(grammar::HYPHEN_RUN)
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
    if !text(node).starts_with(ch::TICK) || !grammar::trailing_code_run(before) {
        return;
    }
    if w.escapes_of(node).first() != Some(&0) {
        w.add_escape(node, 0);
    }
}

fn place_escapes<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    at: usize,
    end: usize,
    flags: u32,
    after_bang: bool,
) -> Option<TrailingBackslash> {
    let &node = nodes.get(at)?;
    if kind(node) == NodeKind::Text {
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
        return TrailingBackslash::pending(w, node, nodes.get(end).copied(), flags);
    }
    escape_braced_key(w, node);
    place::settle_caret_in_note(
        w,
        node,
        at.checked_sub(1).and_then(|i| nodes.get(i)).copied(),
    );
    // Behind an unescaped `!` the bracket reads as span text whatever the caret starts.
    if kind(node) == NodeKind::Span
        && !after_bang
        && super::note_pairs::leading_caret_text(node).is_some()
        && !w.notes.case_eight.contains(&id(node))
        && !stays_bare(w, node)
    {
        escape_leading_caret(w, node, flags);
    }
    None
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

/// C2-W-117: `nodes` without the pairs that are left out, so each written node sees the neighbor it has in the source.
fn without_empty_pairs<'n, 't>(
    w: &mut Writer<'t>,
    nodes: &'n [N<'t>],
    flags: u32,
) -> std::borrow::Cow<'n, [N<'t>]> {
    if !nodes.iter().any(|&node| holds_nothing(node)) {
        return nodes.into();
    }
    let mut written = Vec::with_capacity(nodes.len());
    for &node in nodes {
        if holds_nothing(node) && !wraps_at(w, node, flags) {
            lose_left_out(w, node);
            if let Some(edges) = &mut w.boundaries {
                edges.record_left_out(node);
            }
        } else {
            written.push(node);
        }
    }
    written.into()
}

/// The state of a list of inline nodes between two of its parts.
struct ListRun {
    base: usize,
    line_start: bool,
    last: Option<char>,
    /// C2-I-026: the character a delimiter has before it, which a braced comment leaves as it was.
    seen: Option<char>,
    place: place::Place,
    pending: Option<TrailingBackslash>,
    trailing: Option<TrailingBackslash>,
    fragments: super::boundaries::Fragments,
    /// The nodes of the part, and where it starts in the output with and without what stands before it.
    at: usize,
    end: usize,
    boundary: usize,
    start: usize,
}

/// Each nested node comes through here, and the stack of a WASM host is small. What does not write a nested node is
/// a function of its own, so its values take no stack below.
fn write_inlines_into<'t>(w: &mut Writer<'t>, nodes: &[N<'t>], flags: u32, out: &mut String) {
    let nodes = &*without_empty_pairs(w, nodes, flags);
    let above = w.sources.line_ends_behind.enter();
    let mut run = ListRun {
        base: out.len(),
        line_start: true,
        last: None,
        seen: None,
        place: std::mem::take(&mut w.sources.list_start),
        pending: None,
        trailing: None,
        fragments: super::boundaries::Fragments::default(),
        at: 0,
        end: 0,
        boundary: 0,
        start: 0,
    };
    while run.at < nodes.len() {
        open_part(w, nodes, flags, &mut run, out);
        if !break_into(w, nodes, flags, &run, out) {
            let around = (run.last, run.seen);
            glued_part_into(w, nodes, (run.at, run.end), flags, around, out);
        }
        close_part(w, nodes, flags, &mut run, out);
    }
    run.fragments
        .finish(w.boundaries.as_deref_mut(), out, run.base);
    w.sources.list_end = run.place;
    w.sources.line_ends_behind = above;
}

#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn open_part<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    flags: u32,
    run: &mut ListRun,
    out: &mut String,
) {
    let Some(&node) = nodes.get(run.at) else {
        return;
    };
    run.boundary = out.len();
    // C2-I-023: a line comment starts at the start of a line or after whitespace.
    if is_line_comment(node)
        && !(run.line_start && (run.last.is_some() || run.place.starts_comment()))
    {
        out.push(' ');
        run.last = Some(' ');
        run.seen = run.last;
        run.place = run.place.spaced();
    }
    // C2-L-021: a fragment of a continuation row starts at this node.
    if wraps_at(w, node, flags) {
        fragment_start(out, run.base);
        run.line_start = true;
        run.last = Some('\n');
        run.seen = run.last;
        run.place = place::Place::default();
    }
    run.end = part_end(w, nodes, run.at);
    let after_bang = run.last == Some(ch::LITERAL)
        && !out
            .get(run.base..out.len().saturating_sub(1))
            .is_some_and(|o| o.ends_with('\\'));
    place::settle(w, nodes, run.at, run.place);
    run.trailing = place_escapes(w, nodes, run.at, run.end, flags, after_bang);
    place::enter(w, node, run.place);
    run.start = out.len();
}

#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn close_part<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    flags: u32,
    run: &mut ListRun,
    out: &mut String,
) {
    let Some(&node) = nodes.get(run.at) else {
        return;
    };
    let follows = follows_soft_break(nodes, run.at);
    after_line_end(out, run.start, flags, run.last, follows);
    let part = out.get(run.start..).unwrap_or("");
    let len = part.len();
    run.place = run.place.behind(w, node, part);
    if let Some(c) = part.chars().last() {
        run.last = Some(c);
        match edges::behind_comment(node) {
            None => run.seen = run.last,
            // A comment inside the value can stand last.
            Some(text) => run.seen = text.chars().next_back().or(run.seen),
        }
    }
    run.line_start = run.last == Some('\n') || (run.line_start && part.is_empty());
    if let Some(slash) = run.pending.take() {
        slash.finish(w, flags, out, run.boundary, run.start);
    }
    if let Some(edges) = &mut w.boundaries {
        let part = out.get(out.len().saturating_sub(len)..).unwrap_or("");
        run.fragments
            .record(edges, node, part, out.len().saturating_sub(run.base));
    }
    run.pending = run.trailing.take();
    run.at = run.end;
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

/// C2-W-067: whether the soft break at `at` stands behind another one. In a cell each is written as its own space.
fn follows_soft_break(nodes: &[N<'_>], at: usize) -> bool {
    let is_soft = |at: usize| super::node::is(nodes.get(at).copied(), NodeKind::SoftBreak);
    is_soft(at) && at > 0 && is_soft(at - 1)
}

/// The same for a wrap inside a text node: in a cell its line break follows the line ending of a hard break.
fn after_line_end(
    out: &mut String,
    start: usize,
    flags: u32,
    last: Option<char>,
    is_own_line: bool,
) {
    if flags & IN_CELL != 0
        && !is_own_line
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

#[cfg_attr(target_family = "wasm", inline(never))]
#[cfg_attr(not(target_family = "wasm"), inline)]
fn break_into<'t>(
    w: &mut Writer<'t>,
    nodes: &[N<'t>],
    flags: u32,
    run: &ListRun,
    out: &mut String,
) -> bool {
    let placed = placed_break(w, nodes, run.at, flags, (run.line_start, run.last));
    if let (Some(form), Some(&node)) = (placed, nodes.get(run.at)) {
        lose_atom_attributes(w, node);
        out.push_str(form);
    }
    placed.is_some()
}
