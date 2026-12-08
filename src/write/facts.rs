//! The sidecar facts the writer reads (C2-W-083, C2-W-084): from a supplied
//! sidecar (C2-L-009), or read from the source of a `format` call by the
//! positions of its parse.

use super::node::{N, attrs, caption, children, classes, id, int, list, marker, s, span, text};
use super::state::{Facts, Wrap, Writer};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::inline::{Label, label};
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::BTreeMap;

/// One node entry of a sidecar, as far as the writer reads it.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub path: String,
    pub facts: Facts,
}

/// The entries of a sidecar JSON value (`nodes`).
pub fn from_layout(layout: V<'_>) -> Vec<Entry> {
    list(layout, "nodes")
        .unwrap_or_else(Arr::empty)
        .iter()
        .filter_map(|e| {
            let path = s(e, "path")?.to_string();
            let wraps = list(e, "wraps").map(|ws| {
                ws.iter()
                    .filter_map(|w| {
                        Some(Wrap {
                            line: w.get("line")?.as_i64()?,
                            path: s(w, "path")?.to_string(),
                            offset: usize::try_from(w.get("offset")?.as_u64()?).ok()?,
                            row: w.get("row").and_then(V::as_i64),
                            col: w.get("col").and_then(V::as_i64),
                        })
                    })
                    .collect()
            });
            let spelling = e.get("optionSpelling").filter(|m| m.is_object()).map(|m| {
                let mut out = BTreeMap::new();
                m.each(&mut |k, v| {
                    if let Some(v) = v.as_str() {
                        out.insert(k.to_string(), v.to_string());
                    }
                });
                out
            });
            Some(Entry {
                path,
                facts: Facts {
                    bare: e.get("bare").and_then(V::as_bool),
                    fenced: e.get("fenced").and_then(V::as_bool),
                    hard_break_opener: e.get("hardBreakOpener").and_then(V::as_bool),
                    continuation_lines: e.get("continuationLines").and_then(V::as_i64),
                    wraps,
                    raw_ref: s(e, "rawRef").map(str::to_string),
                    option_spelling: spelling,
                    source_format: s(e, "sourceFormat").map(str::to_string),
                    header_rows: e.get("headerRows").and_then(V::as_i64),
                },
            })
        })
        .collect()
}

pub(super) fn node_at<'t>(doc: N<'t>, path: &str) -> Option<N<'t>> {
    super::node::pointer(doc, path).filter(|v| v.get("type").is_some())
}

/// C2-L-021: whether the wrap at offset 0 of the node at `path` can mark its start.
fn starts_fragment(doc: V<'_>, cell: V<'_>, path: &str) -> bool {
    let Some(cut) = path.rfind("/children/") else {
        return false;
    };
    let Some(parent) = path.get(..cut).and_then(|p| node_at(doc, p)) else {
        return false;
    };
    if children(cell).first().map(id) != Some(id(parent)) {
        return false;
    }
    let Ok(at) = path
        .get(cut + "/children/".len()..)
        .unwrap_or("")
        .parse::<usize>()
    else {
        return false;
    };
    at == 0
        || children(parent)
            .get(at - 1)
            .is_some_and(|b| kind(b) == NodeKind::Text && text(b).ends_with(' '))
}

/// C2-L-020, C2-L-021, C2-L-006: the wrap places of a cell; a contradiction drops all of its wraps.
fn read_wraps<'t>(
    w: &mut Writer<'t>,
    facts: &mut AddrMap<usize, Facts>,
    doc: N<'t>,
    cell: N<'t>,
    entry: &Entry,
) {
    let mut cursors: AddrMap<usize, Vec<usize>> = AddrMap::default();
    let mut starts: AddrSet<usize> = AddrSet::default();
    let wraps = entry
        .facts
        .wraps
        .as_deref()
        .map(super::state::content_order);
    for wrap in wraps.iter().flat_map(|w| w.iter()) {
        let ok = node_at(doc, &wrap.path).is_some_and(|node| {
            if kind(node) != NodeKind::Text {
                if wrap.offset != 0
                    || starts.contains(&id(node))
                    || !starts_fragment(doc, cell, &wrap.path)
                {
                    return false;
                }
                starts.insert(id(node));
                return true;
            }
            let value = text(node);
            let points = cursors.entry(id(node)).or_default();
            let at = wrap.offset;
            if at > value.len() || !value.is_char_boundary(at) {
                return false;
            }
            let fits = if at == 0 {
                points.is_empty()
            } else {
                at > points.last().copied().unwrap_or(0)
                    && value.as_bytes().get(at - 1) == Some(&b' ')
            };
            if fits {
                points.push(at);
            }
            fits
        });
        if !ok {
            if let Some(f) = facts.get_mut(&id(cell)) {
                f.wraps = Some(Vec::new());
            }
            return;
        }
    }
    let points = w.wrap_points.get_or_insert_with(AddrMap::default);
    points.extend(cursors);
    w.wrap_starts
        .get_or_insert_with(AddrSet::default)
        .extend(starts);
}

/// Takes the facts of `entries` into the writer.
pub fn read<'t>(w: &mut Writer<'t>, doc: N<'t>, entries: &[Entry]) {
    let mut facts: AddrMap<usize, Facts> = AddrMap::default();
    for entry in entries {
        let Some(node) = node_at(doc, &entry.path) else {
            continue;
        };
        facts.insert(id(node), entry.facts.clone());
        if entry.facts.wraps.as_ref().is_some_and(|ws| !ws.is_empty()) {
            read_wraps(w, &mut facts, doc, node, entry);
        }
    }
    w.facts = Some(facts);
}

/// The facts the writer reads, read from `src` by the positions of its parse `doc`.
pub fn from_source(doc: V<'_>, src: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    walk(doc, src, &mut String::new(), &mut Vec::new(), &mut out);
    out
}

/// A container that a later line of a paragraph must carry to stand inside it, outermost first.
#[derive(Clone, Copy)]
enum Prefix {
    /// The column its content starts at on its opener line: behind its `>` and one blank.
    Quote(usize),
    /// C2-B-025: an item, description or footnote body owns a line indented past its marker
    /// column, counted from the content column of the quote around it.
    Marker(usize),
}

/// `path` is the pointer of `node`, one buffer extended and cut back per step.
fn walk(node: V<'_>, src: &str, path: &mut String, chain: &mut Vec<Prefix>, out: &mut Vec<Entry>) {
    let mut prefixed = kind(node) == NodeKind::BlockQuote;
    if let Some(facts) = node_facts(node, src, path, chain, out) {
        prefixed &= facts.fenced != Some(true);
        out.push(Entry {
            path: path.clone(),
            facts,
        });
    }
    let quotes = chain
        .iter()
        .filter(|p| matches!(p, Prefix::Quote(_)))
        .count();
    let pushed = if prefixed {
        let at = opener_at(node, src, quotes);
        Some(Prefix::Quote(at.map_or(0, |at| column_of(src, at) + 2)))
    } else if matches!(
        kind(node),
        NodeKind::ListItem | NodeKind::DefinitionDescription | NodeKind::Footnote
    ) {
        let base = chain.iter().rev().find_map(|p| match *p {
            Prefix::Quote(base) => Some(base),
            Prefix::Marker(_) => None,
        });
        span(node).map(|(start, _)| {
            Prefix::Marker(column_of(src, start).saturating_sub(base.unwrap_or(0)))
        })
    } else {
        None
    };
    if let Some(p) = pushed {
        chain.push(p);
    }
    let include = kind(node) == NodeKind::Include;
    super::node::for_each_slot(node, true, &mut |nodes, step, single| {
        if include && step == "children" {
            return;
        }
        for (i, c) in nodes.iter().enumerate() {
            let len = path.len();
            path.push('/');
            path.push_str(step);
            if !single {
                path.push('/');
                push_index(path, i);
            }
            walk(c, src, path, chain, out);
            path.truncate(len);
        }
    });
    if pushed.is_some() {
        chain.pop();
    }
}

/// C2-B-004: the column of byte `at` in its line, a tab advancing to the next multiple of 4.
fn column_of(src: &str, at: usize) -> usize {
    let head = src.get(..at).unwrap_or("");
    let line = &head[head.rfind('\n').map_or(0, |i| i + 1)..];
    line.bytes().fold(
        0,
        |col, b| if b == b'\t' { col / 4 * 4 + 4 } else { col + 1 },
    )
}

fn push_index(path: &mut String, i: usize) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut n = i;
    loop {
        at -= 1;
        if let Some(d) = digits.get_mut(at) {
            *d = b'0' + u8::try_from(n % 10).unwrap_or(0);
        }
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for &d in digits.get(at..).unwrap_or(&[]) {
        path.push(char::from(d));
    }
}

/// The facts of one node, or `None` when its type records none.
fn node_facts(
    node: V<'_>,
    src: &str,
    path: &str,
    chain: &[Prefix],
    out: &mut Vec<Entry>,
) -> Option<Facts> {
    let quote_depth = chain
        .iter()
        .filter(|p| matches!(p, Prefix::Quote(_)))
        .count();
    let mut facts = Facts::default();
    match kind(node) {
        NodeKind::List => {
            let ordered = marker(node).and_then(|m| s(m, "kind")) == Some("ordered");
            let (start, _) = children(node).first().and_then(span).filter(|_| ordered)?;
            facts.bare = Some(src.as_bytes().get(start) == Some(&b'.'));
        }
        NodeKind::BlockQuote => {
            facts.fenced = Some(opener(node, src, quote_depth).is_some_and(|o| o.starts_with(':')));
        }
        NodeKind::Div if classes(node).contains(&super::blocks::HARD_BREAKS_CLASS) => {
            facts.hard_break_opener = opener(node, src, quote_depth).map(|o| {
                o.trim_start_matches(':')
                    .trim_start_matches([' ', '\t'])
                    .starts_with('\\')
            });
        }
        NodeKind::Table => table_facts(node, src, path, quote_depth, out, &mut facts),
        NodeKind::Link | NodeKind::Image if s(node, "key").is_some() => {
            facts.raw_ref = raw_ref(node, src, chain);
        }
        NodeKind::Include => facts.option_spelling = option_spelling(node, src, quote_depth),
        _ => return None,
    }
    Some(facts)
}

/// The offset of a block's opener, behind the attribute and comment lines its span starts with.
/// A later line can start left of the first one, so it is read behind the prefixes of the
/// `quotes` enclosing `>` quotes rather than from the column of the span's start.
fn opener_at(node: V<'_>, src: &str, quotes: usize) -> Option<usize> {
    let (start, end) = span(node)?;
    let b = src.as_bytes();
    let skip = |mut at: usize, set: &[u8]| {
        while b.get(at).is_some_and(|c| set.contains(c)) {
            at += 1;
        }
        at
    };
    let mut at = skip(start, b" \t");
    loop {
        let rest = src.get(at..)?;
        let attribute = rest.starts_with('{') && !rest.starts_with("{{");
        if !attribute && !rest.starts_with("%%") {
            return (at < end.max(start + 1)).then_some(at);
        }
        at += rest.find('\n')? + 1;
        if at >= end {
            return None;
        }
        for _ in 0..quotes {
            at = skip(at, b" \t");
            if b.get(at) != Some(&b'>') {
                break;
            }
            at += 1;
        }
        at = skip(at, b" \t");
    }
}

/// The opener line of a block, behind its attribute lines.
fn opener<'s>(node: V<'_>, src: &'s str, quotes: usize) -> Option<&'s str> {
    let at = opener_at(node, src, quotes)?;
    let rest = src.get(at..)?;
    Some(
        rest.get(..rest.find('\n').unwrap_or(rest.len()))?
            .trim_end_matches('\r'),
    )
}

fn attribute_text<'s>(node: V<'_>, src: &'s str, quotes: usize) -> &'s str {
    let (Some((start, _)), Some(at)) = (span(node), opener_at(node, src, quotes)) else {
        return "";
    };
    src.get(start..at).unwrap_or("")
}

fn table_facts(
    node: V<'_>,
    src: &str,
    path: &str,
    quotes: usize,
    out: &mut Vec<Entry>,
    facts: &mut Facts,
) {
    let Some(head) = opener(node, src, quotes) else {
        return;
    };
    if head.starts_with('|') {
        facts.source_format = Some("pipe".into());
        rows(node, src, opener_at(node, src, quotes), path, out);
        return;
    }
    let word = head.trim_start_matches('`');
    facts.source_format = Some(
        if word.starts_with("tsv") {
            "tsv"
        } else {
            "csv"
        }
        .into(),
    );
    if declares_header_rows(attribute_text(node, src, quotes)) {
        let count = children(node)
            .iter()
            .filter(|g| kind(g) == NodeKind::TableHead)
            .map(|g| {
                children(g)
                    .iter()
                    .filter(|r| kind(r) == NodeKind::TableRow)
                    .count()
            })
            .sum::<usize>();
        facts.header_rows = i64::try_from(count).ok();
    }
}

/// C2-L-057: whether the attribute lines give `header-rows` a valid count (C2-B-210).
fn declares_header_rows(text: &str) -> bool {
    if !text.contains("header-rows") {
        return false;
    }
    let mut block = crate::attr::AttrBlock::default();
    for line in text.lines() {
        if let Some((parsed, _)) = line
            .find('{')
            .filter(|&at| line.get(..at).is_some_and(|p| !p.contains("%%")))
            .and_then(|at| crate::attr::parse_block(line, at))
        {
            block.merge(parsed);
        }
    }
    block
        .attrs
        .get("header-rows")
        .is_some_and(|v| v.bytes().all(|b| b.is_ascii_digit()))
}

/// The cell fragments of a row line or a continuation line: the text between unescaped pipes.
fn fragments(line: &str) -> Vec<&str> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut start = 1;
    let mut at = 1;
    while at < b.len() {
        match b.get(at) {
            Some(b'\\') => at += 2,
            Some(b'`') => {
                let run = b
                    .get(at..)
                    .map_or(0, |r| r.iter().take_while(|&&x| x == b'`').count());
                let mut k = at + run;
                let mut closed = None;
                while k < b.len() {
                    if b.get(k) == Some(&b'`') {
                        let n = b
                            .get(k..)
                            .map_or(0, |r| r.iter().take_while(|&&x| x == b'`').count());
                        if n == run {
                            closed = Some(k + n);
                            break;
                        }
                        k += n;
                    } else {
                        k += 1;
                    }
                }
                at = closed.unwrap_or(at + run);
            }
            Some(b'|') => {
                out.push(line.get(start..at).unwrap_or(""));
                start = at + 1;
                at += 1;
            }
            _ => at += 1,
        }
    }
    out
}

fn unescaped_len(fragment: &str) -> usize {
    let b = fragment.as_bytes();
    let mut len = 0;
    let mut at = 0;
    while at < b.len() {
        if b.get(at) == Some(&b'\\') && b.get(at + 1).is_some_and(u8::is_ascii_punctuation) {
            at += 1;
        }
        // C2-B-218: the parser's text child has U+FFFD (three UTF-8 bytes)
        // where the source has one NUL byte. Wrap offsets address that child.
        len += if b.get(at) == Some(&0) { 3 } else { 1 };
        at += 1;
    }
    len
}

/// The content of the first fragment of a cell on its row line: without its header mark and its brace block.
/// A cell that is no header keeps a leading `=` as text (carve-rs#5185).
/// A leading brace run is the cell's attribute block only where the cell has attributes; otherwise it is text.
fn content_fragment(fragment: &str, header: bool, attributed: bool) -> &str {
    let t = if header {
        fragment.strip_prefix('=').unwrap_or(fragment)
    } else {
        fragment
    };
    let t = if attributed && t.starts_with('{') {
        t.find('}').and_then(|p| t.get(p + 1..)).unwrap_or(t)
    } else {
        t
    };
    t.trim_matches([' ', '\t'])
}

/// A table's later lines can start in another column than its first row.
fn table_source_line(line: &str, column: usize, first: bool) -> &str {
    let anchored = line.get(column..).unwrap_or("");
    if first {
        return if anchored.starts_with('|') {
            anchored.trim_end_matches('\r')
        } else {
            ""
        };
    }
    let early_continuation = line.get(..column).and_then(|prefix| prefix.find('+'));
    let at = early_continuation
        .or_else(|| anchored.starts_with(['|', '+']).then_some(column))
        .or_else(|| line.find(['|', '+']));
    let Some(at) = at else { return "" };
    let prefix = line.get(..at).unwrap_or("");
    if prefix.contains("%%") || prefix.contains('{') {
        return "";
    }
    line.get(at..).unwrap_or("").trim_end_matches('\r')
}

fn rows(table: V<'_>, src: &str, first_row: Option<usize>, path: &str, out: &mut Vec<Entry>) {
    let (Some((_, table_end)), Some(start)) = (span(table), first_row) else {
        return;
    };
    // A table's source span includes its caption. Caption text cannot supply
    // row or continuation spelling facts, even when it contains `+` or `|`.
    let end = caption(table)
        .and_then(span)
        .map_or(table_end, |(caption_start, _)| caption_start.min(table_end));
    let line_start = src
        .get(..start)
        .and_then(|p| p.rfind('\n'))
        .map_or(0, |p| p + 1);
    let column = start - line_start;
    let Some(body) = src.get(line_start..end) else {
        return;
    };
    let mut lines: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in body.split('\n') {
        let l = table_source_line(line, column, lines.is_empty());
        if l.starts_with('|') {
            lines.push((l, Vec::new()));
        } else if l.starts_with('+')
            && let Some(last) = lines.last_mut()
        {
            last.1.push(l);
        }
    }
    let mut rows = Vec::new();
    for (g, group) in children(table).iter().enumerate() {
        for (r, row) in children(group).iter().enumerate() {
            if kind(row) == NodeKind::TableRow {
                rows.push((g, r, row));
            }
        }
    }
    if rows.len() != lines.len() {
        return;
    }
    for ((g, r, row), (first, more)) in rows.into_iter().zip(lines) {
        if !more.is_empty() {
            let row_path = format!("{path}/children/{g}/children/{r}");
            row_facts(row, src, first, &more, &row_path, out);
        }
    }
}

fn row_facts(
    row: V<'_>,
    src: &str,
    line: &str,
    continuation: &[&str],
    path: &str,
    out: &mut Vec<Entry>,
) {
    if continuation.is_empty() {
        return;
    }
    out.push(Entry {
        path: path.to_string(),
        facts: Facts {
            continuation_lines: i64::try_from(continuation.len()).ok(),
            ..Facts::default()
        },
    });
    let first = fragments(line);
    let more: Vec<Vec<&str>> = continuation.iter().map(|l| fragments(l)).collect();
    for (c, cell) in children(row).iter().enumerate() {
        let Some(block) = children(cell).single() else {
            continue;
        };
        let inlines = children(block);
        if inlines.is_empty() {
            continue;
        }
        // C2-B-184: a cell over several columns takes its own column first, then each covered one.
        let span = int(cell, "colspan")
            .and_then(|n| u64::try_from(n).ok())
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n > 1);
        // Each fragment with its continuation row and covered column.
        let header = super::node::flag(cell, "header");
        let attributed = attrs(cell).is_some();
        let mut parts = vec![(
            first
                .get(c)
                .map_or("", |f| content_fragment(f, header, attributed)),
            0,
            0,
        )];
        for col in 0..span.unwrap_or(1) {
            for (k, m) in more.iter().enumerate() {
                let part = m.get(c + col).map_or("", |f| f.trim_matches([' ', '\t']));
                parts.push((part, k + 1, col));
            }
        }
        parts.retain(|p| !p.0.is_empty());
        if parts.iter().all(|p| p.1 == 0) {
            continue;
        }
        let base = format!("{path}/children/{c}/children/0/children");
        let ranges: Vec<(usize, usize)> = parts
            .iter()
            .map(|p| {
                let at = offset_in(src, p.0);
                (at, at + p.0.len())
            })
            .collect();
        let kids: Vec<V<'_>> = if parts.len() > 1 {
            inlines.iter().collect()
        } else {
            Vec::new()
        };
        let located = locate_wraps(src, &ranges, &kids);
        let mut wraps = Vec::new();
        for (n, &(_, k, col)) in parts.iter().enumerate() {
            if k == 0 {
                continue;
            }
            // C2-L-021: a cell whose first piece stands in a continuation row starts there,
            // whatever its first inline; a later piece is a break in a text child (C2-L-020).
            let wrap = match n.checked_sub(1) {
                None => Some((0, 0)),
                Some(m) => located.get(m).copied().flatten(),
            };
            if let Some((child, offset)) = wrap {
                wraps.push(Wrap {
                    line: i64::try_from(k).unwrap_or(0),
                    path: format!("{base}/{child}"),
                    offset,
                    row: None,
                    col: span.map(|_| i64::try_from(col).unwrap_or(0)),
                });
            }
        }
        if !wraps.is_empty() {
            out.push(Entry {
                path: format!("{path}/children/{c}"),
                facts: Facts {
                    wraps: Some(wraps),
                    ..Facts::default()
                },
            });
        }
    }
}

/// The byte offset of `part`, a slice of `src`, in `src`.
fn offset_in(src: &str, part: &str) -> usize {
    (part.as_ptr() as usize).saturating_sub(src.as_ptr() as usize)
}

/// The end of the label in `raw`, the source from `start` to the end of the reference `node` (C2-L-049). An
/// attribute value can hold brackets, so it is read forward from the end of the content.
fn label_end(node: V<'_>, raw: &str, start: usize) -> Option<usize> {
    let content = if kind(node) == NodeKind::Image {
        alt_end(raw, s(node, "alt").unwrap_or(""))
    } else {
        let last = children(node).last().and_then(span);
        last.map_or(1, |(_, end)| end.saturating_sub(start))
    };
    let closed_at = |at| match label(raw, at, false) {
        Label::Ok(_, end) => Some(end),
        _ => None,
    };
    let close = closed_at(content)?;
    match s(node, "refForm") {
        Some("shortcut") => Some(close),
        _ => closed_at(close + 1),
    }
}

/// Where the source of `alt` ends in `raw`, whose first byte is the opening bracket. Container prefixes are no
/// part of `alt`, so a character that does not match is skipped.
fn alt_end(raw: &str, alt: &str) -> usize {
    if !alt.contains('\\') && raw.get(1..).is_some_and(|r| r.starts_with(alt)) {
        return alt.len() + 1;
    }
    let mut left = alt.chars().peekable();
    let mut source = raw.char_indices().skip(1).peekable();
    while left.peek().is_some() {
        let Some((_, mut ch)) = source.next() else {
            break;
        };
        if ch == '\\'
            && let Some((_, escaped)) = source.next_if(|(_, c)| c.is_ascii_punctuation())
        {
            ch = escaped;
        }
        left.next_if_eq(&ch);
    }
    source.peek().map_or(raw.len(), |&(at, _)| at)
}

fn raw_ref(node: V<'_>, src: &str, chain: &[Prefix]) -> Option<String> {
    let (start, end) = span(node)?;
    let start = if kind(node) == NodeKind::Image {
        start + 1
    } else {
        start
    };
    let raw = src.get(start..end)?;
    // The brace block is written from the fields; `{:lang}` alone sets no `attrs` (C2-W-048).
    let raw = if node.get("attrs").is_some() || node.get("lang").is_some() {
        raw.get(..label_end(node, raw, start)?)?
    } else {
        raw
    };
    if !raw.contains('\n') {
        return Some(raw.to_string());
    }
    // C2-B-010: the CR of a CRLF break is not part of the line.
    let lines: Vec<String> = raw
        .split('\n')
        .enumerate()
        .map(|(i, l)| {
            let l = l.strip_suffix('\r').unwrap_or(l);
            if i == 0 {
                return l.to_string();
            }
            later_line_text(l, chain).to_string()
        })
        .collect();
    Some(lines.join("\n"))
}

/// The text of a later line of a paragraph: behind the prefixes of the containers that own it.
/// The first container that does not own the line makes it a lazy line, and the containers
/// inside that one strip nothing from it (C2-B-024, C2-B-026).
fn later_line_text<'s>(line: &'s str, chain: &[Prefix]) -> &'s str {
    line.get(owned_prefix(line, chain)..)
        .unwrap_or("")
        .trim_start_matches([' ', '\t'])
}

/// The end of the prefixes of the containers in `chain` that own `line`. An item counts its
/// indent from the content of the innermost owning quote: its `>` and one blank after it.
fn owned_prefix(line: &str, chain: &[Prefix]) -> usize {
    let (mut at, mut base) = (0, 0);
    for p in chain {
        let t = line.get(at..).unwrap_or("").trim_start_matches([' ', '\t']);
        let first = line.len() - t.len();
        match *p {
            Prefix::Quote(_) => {
                // A `>` before a non-blank is label text on a lazy line, not a quote marker.
                if !t
                    .strip_prefix('>')
                    .is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t']))
                {
                    break;
                }
                at = first + 1;
                base = column_of(line, at) + 1;
            }
            Prefix::Marker(col) => {
                if t.is_empty() || column_of(line, first).saturating_sub(base) <= col {
                    break;
                }
            }
        }
    }
    at
}

fn option_spelling(node: V<'_>, src: &str, quotes: usize) -> Option<BTreeMap<String, String>> {
    let line = opener(node, src, quotes)?;
    let b = line.as_bytes();
    let options = node.get("options").filter(|o| o.is_object())?;
    let mut out = BTreeMap::new();
    let mut at = 0;
    while at < b.len() {
        if b.get(at) != Some(&b'@') {
            at += 1;
            continue;
        }
        let key_end = at
            + 1
            + b.get(at + 1..).map_or(0, |r| {
                r.iter()
                    .take_while(|x| x.is_ascii_alphanumeric() || **x == b'_' || **x == b'-')
                    .count()
            });
        let key = line.get(at + 1..key_end).unwrap_or("");
        if b.get(key_end) != Some(&b':') {
            at = key_end.max(at + 1);
            continue;
        }
        let v = key_end + 1;
        let v_end = match b.get(v) {
            Some(&q @ (b'"' | b'\'')) => {
                let mut k = v + 1;
                while k < b.len() && b.get(k) != Some(&q) {
                    k += if b.get(k) == Some(&b'\\') { 2 } else { 1 };
                }
                (k + 1).min(b.len())
            }
            _ => {
                v + b.get(v..).map_or(0, |r| {
                    r.iter()
                        .take_while(|x| !matches!(x, b'@' | b'}' | b' ' | b'\t'))
                        .count()
                })
            }
        };
        if options.get(key).is_some() && !out.contains_key(key) {
            out.insert(
                key.to_string(),
                line.get(v..v_end).unwrap_or("").to_string(),
            );
        }
        at = v_end.max(at + 1);
    }
    (!out.is_empty()).then_some(out)
}

/// C2-L-020, C2-L-021: where each fragment of a cell behind its first starts among `kids`, the
/// inline children of the cell's paragraph. `pieces` are the source ranges of the fragments that
/// are not empty, in the order the reader joins them with one space each (C2-B-184), so the
/// content is read in those coordinates and a node other than text is placed by its position.
/// Gives, for each piece behind the first, the index of the text child that holds the joining
/// space and the byte offset behind it, or `None` where no text child among `kids` holds it.
pub(crate) fn locate_wraps(
    src: &str,
    pieces: &[(usize, usize)],
    kids: &[V<'_>],
) -> Vec<Option<(usize, usize)>> {
    if pieces.len() < 2 {
        return Vec::new();
    }
    let (content, starts) = wrap_content(src, pieces);
    let ranges = child_ranges(&content, &starts, pieces, kids);
    let mut child = 0;
    starts
        .iter()
        .skip(1)
        .map(|&c| {
            let space = c - 1;
            while ranges
                .get(child)
                .is_some_and(|r| r.is_none_or(|(_, b)| b <= space))
            {
                child += 1;
            }
            let (a, b) = ranges.get(child).copied().flatten()?;
            let kid = *kids.get(child)?;
            if kind(kid) != NodeKind::Text || !(a <= space && space < b) {
                return None;
            }
            let offset = unescaped_len(content.get(a..space)?) + 1;
            (text(kid).as_bytes().get(offset - 1) == Some(&b' ')).then_some((child, offset))
        })
        .collect()
}

fn wrap_content(src: &str, pieces: &[(usize, usize)]) -> (String, Vec<usize>) {
    let mut content = String::new();
    let mut starts = Vec::with_capacity(pieces.len());
    for (k, &(a, b)) in pieces.iter().enumerate() {
        if k > 0 {
            content.push(' ');
        }
        starts.push(content.len());
        content.push_str(src.get(a..b).unwrap_or(""));
    }
    (content, starts)
}

fn child_ranges(
    content: &str,
    starts: &[usize],
    pieces: &[(usize, usize)],
    kids: &[V<'_>],
) -> Vec<Option<(usize, usize)>> {
    // Children come in content order, so the piece of each position is found moving forward.
    let mut cursor = 0;
    let mut to_content = |at: usize, end: bool| {
        while let Some(&(a, b)) = pieces.get(cursor) {
            let inside = if end {
                a < at && at <= b
            } else {
                a <= at && at < b
            };
            if inside {
                return starts.get(cursor).map(|&c| c + at - a);
            }
            cursor += 1;
        }
        None
    };
    // The content range of each child: a node other than text by its position, a text child
    // the gap between its neighbors. A node without a position leaves the rest unknown.
    let mut ranges: Vec<Option<(usize, usize)>> = Vec::with_capacity(kids.len());
    let mut from = Some(0);
    let mut open_text = None;
    for (i, &kid) in kids.iter().enumerate() {
        if kind(kid) == NodeKind::Text {
            ranges.push(None);
            open_text = Some(i);
            continue;
        }
        let range = span(kid).and_then(|(a, b)| {
            let start = to_content(a, false)?;
            Some((start, to_content(b, true)?))
        });
        if let (Some(t), Some(f), Some((start, _))) = (open_text.take(), from, range)
            && let Some(r) = ranges.get_mut(t)
        {
            *r = Some((f, start));
        }
        from = range.map(|r| r.1);
        ranges.push(range);
    }
    if let (Some(t), Some(f)) = (open_text, from)
        && let Some(r) = ranges.get_mut(t)
    {
        *r = Some((f, content.len()));
    }
    ranges
}
