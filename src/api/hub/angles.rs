//! The 0.1 native angle destination with an escaped line ending
//! (carve#7054): `[a](<a\` and `b>)` on the next line link to `a%5C%0Ab`.
//! Port of carve-js `gfm-angle-destinations.ts`; the input has LF endings.

use super::recovery::{Candidate, link_candidates};
use comrak::nodes::{AstNode, NodeValue};
use std::collections::HashMap;

pub(super) struct Edit {
    start: usize,
    end: usize,
    replacement: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Quote,
    List,
}

#[derive(Clone, Copy)]
struct Prefix {
    kind: Kind,
    width: usize,
}

const fn horizontal(c: Option<&u8>) -> bool {
    matches!(c, Some(b' ' | b'\t'))
}

fn parse_prefixes(b: &[u8], start: usize) -> Vec<Prefix> {
    let mut prefixes = Vec::new();
    let mut at = start;
    while at < start + 3 && b.get(at) == Some(&b' ') {
        at += 1;
    }
    while let Some(&c) = b.get(at) {
        if c == b'>' {
            let width = if horizontal(b.get(at + 1)) { 2 } else { 1 };
            prefixes.push(Prefix {
                kind: Kind::Quote,
                width,
            });
            at += width;
            continue;
        }
        if !matches!(c, b'-' | b'*' | b'+') || !horizontal(b.get(at + 1)) {
            break;
        }
        let mut width = 1;
        while horizontal(b.get(at + width)) {
            width += 1;
        }
        prefixes.push(Prefix {
            kind: Kind::List,
            width,
        });
        at += width;
    }
    prefixes
}

fn previous_line(b: &[u8], start: usize) -> Option<usize> {
    if start == 0 {
        return None;
    }
    let end = start - 1;
    Some(
        b.get(..end)
            .and_then(|head| head.iter().rposition(|&c| c == b'\n'))
            .map_or(0, |p| p + 1),
    )
}

fn line_end(b: &[u8], start: usize) -> usize {
    b.get(start..)
        .and_then(|rest| rest.iter().position(|&c| c == b'\n'))
        .map_or(b.len(), |p| start + p)
}

fn empty_quote_line(b: &[u8], start: usize) -> bool {
    let line = b.get(start..line_end(b, start)).unwrap_or(&[]);
    let mut quotes = 0;
    for &c in line {
        match c {
            b'>' => quotes += 1,
            b' ' | b'\t' => {}
            _ => return false,
        }
    }
    quotes > 0
}

fn prefixes_before(b: &[u8], start: usize, cache: &mut HashMap<usize, Vec<Prefix>>) -> Vec<Prefix> {
    let mut pending = Vec::new();
    let mut line = start;
    let mut prefixes = loop {
        if let Some(cached) = cache.get(&line) {
            break cached.clone();
        }
        let explicit = parse_prefixes(b, line);
        if !explicit.is_empty() {
            let found = if empty_quote_line(b, line) {
                Vec::new()
            } else {
                explicit
            };
            cache.insert(line, found.clone());
            break found;
        }
        let previous = previous_line(b, line);
        let blank = previous.is_none_or(|p| {
            b.get(p..line)
                .is_none_or(|s| s.iter().all(u8::is_ascii_whitespace))
        });
        if blank {
            cache.insert(line, Vec::new());
            break Vec::new();
        }
        pending.push(line);
        line = previous.unwrap_or(0);
    };
    for &at in pending.iter().rev() {
        prefixes.retain(|p| p.kind == Kind::Quote);
        cache.insert(at, prefixes.clone());
    }
    prefixes
}

fn continuation_prefix_end(b: &[u8], at: usize, prefix: Prefix) -> usize {
    if prefix.kind == Kind::Quote {
        let mut marker = at;
        while horizontal(b.get(marker)) {
            marker += 1;
        }
        if b.get(marker) != Some(&b'>') {
            return at;
        }
        return marker + if horizontal(b.get(marker + 1)) { 2 } else { 1 };
    }
    let mut width = 0;
    while width < prefix.width && horizontal(b.get(at + width)) {
        width += 1;
    }
    if width < prefix.width { at } else { at + width }
}

fn continuation_edit(b: &[u8], slash: usize, prefixes: &[Prefix]) -> Edit {
    let mut index = slash + 2;
    let mut consumed = 0;
    for &prefix in prefixes {
        let next = continuation_prefix_end(b, index, prefix);
        if next == index {
            break;
        }
        index = next;
        consumed += 1;
    }
    let start = index;
    while horizontal(b.get(index)) {
        index += 1;
    }
    let mut replacement = String::from("%5C%0A");
    if consumed != prefixes.len() {
        for &c in b.get(start..index).unwrap_or(&[]) {
            replacement.push_str(if c == b'\t' { "%09" } else { "%20" });
        }
    }
    Edit {
        start: slash,
        end: index,
        replacement,
    }
}

fn tail_space(c: Option<&u8>) -> bool {
    horizontal(c) || c == Some(&b'\n')
}

fn tail_closes(b: &[u8], after_angle: usize, failed: &mut HashMap<u8, usize>) -> bool {
    let mut at = after_angle;
    while tail_space(b.get(at)) {
        at += 1;
    }
    let close = match b.get(at) {
        Some(b')') => return true,
        Some(&q @ (b'"' | b'\'')) => q,
        Some(b'(') => b')',
        _ => return false,
    };
    at += 1;
    if at < failed.get(&close).copied().unwrap_or(0) {
        return false;
    }
    while at < b.len() && b.get(at) != Some(&close) {
        if b.get(at) == Some(&b'\\') {
            at += 1;
        }
        at += 1;
    }
    if b.get(at) != Some(&close) {
        failed.insert(close, at);
        return false;
    }
    at += 1;
    while tail_space(b.get(at)) {
        at += 1;
    }
    b.get(at) == Some(&b')')
}

fn angle_edits_at(
    b: &[u8],
    at: usize,
    prefixes: &[Prefix],
    failed: &mut HashMap<u8, usize>,
) -> (Vec<Edit>, usize) {
    let mut start = at + 2;
    while horizontal(b.get(start)) {
        start += 1;
    }
    if b.get(start) != Some(&b'<') {
        return (Vec::new(), start);
    }
    let mut edits = Vec::new();
    let mut index = start + 1;
    while let Some(&c) = b.get(index) {
        match c {
            b'>' => {
                let keep = !edits.is_empty() && tail_closes(b, index + 1, failed);
                return (if keep { edits } else { Vec::new() }, index + 1);
            }
            b'<' | b'\n' => return (Vec::new(), index + 1),
            b'\\' if b.get(index + 1) == Some(&b'\n') => {
                let edit = continuation_edit(b, index, prefixes);
                index = edit.end;
                edits.push(edit);
            }
            b'\\' => index += 2,
            _ => index += 1,
        }
    }
    (Vec::new(), b.len())
}

pub(super) fn apply(input: &str, edits: &[Edit]) -> Option<String> {
    let mut out = String::with_capacity(input.len() + edits.len() * 8);
    let mut previous = 0;
    for edit in edits {
        out.push_str(input.get(previous..edit.start)?);
        out.push_str(&edit.replacement);
        previous = edit.end;
    }
    out.push_str(input.get(previous..)?);
    Some(out)
}

/// The offsets in the edited text where each edit joined two lines.
pub(super) fn joined(edits: &[Edit]) -> Vec<usize> {
    let mut shift: isize = 0;
    edits
        .iter()
        .map(|edit| {
            let at = edit.start.saturating_add_signed(shift);
            let len = isize::try_from(edit.replacement.len()).unwrap_or(0);
            let gone = isize::try_from(edit.end - edit.start).unwrap_or(0);
            shift += len - gone;
            at
        })
        .collect()
}

/// The edits for 0.1 native angle destinations whose escaped line ending the parser rejects.
pub(super) fn multiline_angles<'a>(input: &str, root: &'a AstNode<'a>) -> Vec<Edit> {
    if !input.contains("](") || !input.contains("\\\n") {
        return Vec::new();
    }
    let b = input.as_bytes();
    let mut edits: Vec<Edit> = Vec::new();
    let mut cache = HashMap::new();
    let mut failed = HashMap::new();
    let mut scanned_end = 0;
    for Candidate {
        at,
        eligible,
        line_start,
    } in link_candidates(input, root)
    {
        if !eligible || at < scanned_end {
            continue;
        }
        let prefixes = prefixes_before(b, line_start, &mut cache);
        let (found, end) = angle_edits_at(b, at, &prefixes, &mut failed);
        scanned_end = end.max(at + 2);
        edits.extend(found);
    }
    edits.sort_by_key(|e| e.start);
    edits.dedup_by_key(|e| e.start);
    edits
}

/// Keeps only the edits that became part of a parsed link or image destination.
pub(super) fn keep_parsed<'a>(edits: Vec<Edit>, root: &'a AstNode<'a>, edited: &str) -> Vec<Edit> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(edited.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let spans: Vec<(usize, usize, String)> = root
        .descendants()
        .filter_map(|node| {
            let data = node.data.borrow();
            let url = match &data.value {
                NodeValue::Link(link) | NodeValue::Image(link) => link.url.clone(),
                _ => return None,
            };
            let pos = data.sourcepos;
            let start = starts
                .get(pos.start.line.checked_sub(1)?)?
                .checked_add(pos.start.column.checked_sub(1)?)?;
            let end = starts
                .get(pos.end.line.checked_sub(1)?)?
                .checked_add(pos.end.column)?;
            Some((start, end, url))
        })
        .collect();
    let mut shift: isize = 0;
    let mut kept = Vec::with_capacity(edits.len());
    for edit in edits {
        let start = edit.start.checked_add_signed(shift).unwrap_or(0);
        let end = start + edit.replacement.len();
        let len = isize::try_from(edit.replacement.len()).unwrap_or(0);
        let gone = isize::try_from(edit.end - edit.start).unwrap_or(0);
        shift += len - gone;
        if spans
            .iter()
            .any(|(s, e, url)| *s <= start && end <= *e && url.contains(&edit.replacement))
        {
            kept.push(edit);
        }
    }
    kept
}

const fn cmark_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c')
}

fn is_space(c: char) -> bool {
    c.is_ascii() && cmark_space(c as u8)
}

fn spaces_at(b: &[u8], at: usize) -> usize {
    b.get(at..).map_or(0, |rest| {
        rest.iter().take_while(|&&c| cmark_space(c)).count()
    })
}

/// Comrak trims the edges of a destination; micromark keeps the spaces of
/// `[x](< >)`, which the 0.1 importer writes as `%20`. `start..=end` is the
/// source comrak reports for one inline link or image (for a title on a later
/// line it ends with the first line); returns `url` with the trimmed edges back.
pub(super) fn untrimmed(text: &str, start: usize, end: usize, url: &str) -> Option<String> {
    let mut from = start;
    while let Some(at) = text.get(from..=end)?.find("](") {
        from += at + 2;
        if let Some((lt, gt)) = angle_destination(text.as_bytes(), from, end) {
            return padded(text.get(lt + 1..gt)?, url);
        }
    }
    None
}

/// The `<` and `>` of the angle destination opened after the `](` at `opener`,
/// when its link closes where comrak says it does.
fn angle_destination(b: &[u8], opener: usize, end: usize) -> Option<(usize, usize)> {
    let lt = opener + spaces_at(b, opener);
    if b.get(lt) != Some(&b'<') {
        return None;
    }
    let gt = angle_close(b, lt + 1)?;
    let close = link_close(b, gt + 1)?;
    // Comrak ends a link with a title on a later line at its first line.
    let cut = close > end && b.get(end + 1) == Some(&b'\n') && gt <= end;
    (close == end || cut).then_some((lt, gt))
}

/// `url` with the edges comrak trimmed off `content` put back.
fn padded(content: &str, url: &str) -> Option<String> {
    let core = content.trim_matches(is_space);
    if core.len() == content.len() || url.is_empty() != core.is_empty() {
        return None;
    }
    if core.is_empty() {
        return Some(content.to_owned());
    }
    let lead = content.len() - content.trim_start_matches(is_space).len();
    let tail = content.get(lead + core.len()..)?;
    Some(format!("{}{url}{tail}", content.get(..lead)?))
}

fn angle_close(b: &[u8], mut at: usize) -> Option<usize> {
    loop {
        match b.get(at)? {
            b'\\' => at += 2,
            b'>' => return Some(at),
            b'<' | b'\n' | b'\r' => return None,
            _ => at += 1,
        }
    }
}

/// The closing `)` after an angle destination: whitespace, an optional title
/// after whitespace, whitespace.
fn link_close(b: &[u8], at: usize) -> Option<usize> {
    let spaces = spaces_at(b, at);
    let at = at + spaces;
    let closer = match b.get(at)? {
        b')' => return Some(at),
        b'"' => b'"',
        b'\'' => b'\'',
        b'(' => b')',
        _ => return None,
    };
    if spaces == 0 {
        return None;
    }
    let after = title_close(b, at + 1, closer)? + 1;
    let at = after + spaces_at(b, after);
    (b.get(at) == Some(&b')')).then_some(at)
}

fn title_close(b: &[u8], mut at: usize, closer: u8) -> Option<usize> {
    loop {
        match b.get(at)? {
            b'\\' => at += 2,
            &c if c == closer => return Some(at),
            b'(' if closer == b')' => return None,
            _ => at += 1,
        }
    }
}

/// The source offset of `logical`, an offset comrak reports inside a table
/// cell that starts at `cell`: comrak reads each `\|` there as one byte.
pub(super) fn cell_offset(text: &str, cell: usize, logical: usize) -> usize {
    let b = text.as_bytes();
    let (mut raw, mut at) = (cell, cell);
    while at < logical {
        raw += if b.get(raw) == Some(&b'\\') && b.get(raw + 1) == Some(&b'|') {
            2
        } else {
            1
        };
        at += 1;
    }
    raw
}
