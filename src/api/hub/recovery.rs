//! The 0.1 recovery of an inline link or image whose destination holds an
//! unmatched `(` before its title (carve#7054): `[a](/x( "t")` is a link to
//! `/x(` titled `t`. Each unmatched opener gets a backslash before comrak
//! reads the input, as carve-js `recoverNativeDestinations` does.

use comrak::nodes::{AstNode, NodeValue, Sourcepos};
use std::collections::HashMap;

pub(super) struct Candidate {
    pub(super) at: usize,
    pub(super) eligible: bool,
}

/// The recovered input.
pub(super) struct Recovered {
    pub(super) text: String,
    /// Inserted escapes before invalid angle destination parentheses.
    pub(super) shields: Vec<usize>,
}

struct Shielded {
    text: String,
    positions: Vec<usize>,
}

/// `input` with native destinations recovered and invalid GFM angle links shielded, or `None`.
pub(super) fn recover_destinations(
    input: &str,
    options: &comrak::Options<'_>,
) -> Option<Recovered> {
    let title_source = shield_invalid_titles(input, options);
    let input = title_source.as_deref().unwrap_or(input);
    let maybe_native = native_candidate(input.as_bytes());
    let maybe_angle = input
        .match_indices("](")
        .any(|(at, _)| angle_line_break_at(input.as_bytes(), at));
    if !maybe_native && !maybe_angle {
        return title_source.map(|text| Recovered {
            text,
            shields: Vec::new(),
        });
    }
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, input, options);
    // Micromark rejects a line ending inside `<...>` as a link destination. Comrak
    // accepts some of them, so hide the opening destination parenthesis from
    // its inline link parser. The label remains visible to shortcut references.
    let shielded = maybe_angle
        .then(|| shield_multiline_angles(input, root))
        .flatten();
    let first = shielded.as_ref().map_or(input, |s| s.text.as_str());
    let recover_native = if shielded.is_some() {
        native_candidate(first.as_bytes())
    } else {
        maybe_native
    };
    if !recover_native {
        return shielded.map_or_else(
            || {
                title_source.map(|text| Recovered {
                    text,
                    shields: Vec::new(),
                })
            },
            |s| {
                Some(Recovered {
                    text: s.text,
                    shields: s.positions,
                })
            },
        );
    }
    let reparsed = comrak::Arena::new();
    let root = if shielded.is_some() {
        comrak::parse_document(&reparsed, first, options)
    } else {
        root
    };
    if let Some((text, inserted)) = native_destinations(first, root) {
        let shields = shielded.map_or_else(Vec::new, |s| {
            s.positions
                .into_iter()
                .map(|at| at + inserted.partition_point(|&i| i <= at))
                .collect()
        });
        return Some(Recovered { text, shields });
    }
    shielded.map_or_else(
        || {
            title_source.map(|text| Recovered {
                text,
                shields: Vec::new(),
            })
        },
        |s| {
            Some(Recovered {
                text: s.text,
                shields: s.positions,
            })
        },
    )
}

/// A title's escaped closing delimiter is text, even when Comrak accepts it as
/// a link or silently consumes its definition. Hide that candidate's opener
/// from Comrak so the original characters are read as ordinary text.
pub(super) fn shield_invalid_titles(input: &str, options: &comrak::Options<'_>) -> Option<String> {
    let escaped_closer = input.contains("\\\"") || input.contains("\\'") || input.contains("\\)");
    if !escaped_closer || (!input.contains("](") && !input.contains("]:")) {
        return None;
    }
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, input, options);
    let starts = line_starts(input);
    let mut positions = inline_title_shields(input, root, &starts);
    positions.extend(definition_title_shields(input, root, &starts));
    insert_shields(input, positions)
}

fn inline_title_shields<'a>(input: &str, root: &'a AstNode<'a>, starts: &[usize]) -> Vec<usize> {
    let links = indexed_ranges(
        root.descendants()
            .filter_map(|node| {
                let data = node.data.borrow();
                matches!(data.value, NodeValue::Link(_) | NodeValue::Image(_))
                    .then(|| range(starts, data.sourcepos))
                    .flatten()
            })
            .collect(),
    );
    link_candidates(input, root)
        .into_iter()
        .filter(|candidate| {
            candidate.eligible
                && invalid_title(input.as_bytes(), candidate.at + 2, false)
                && range_contains(&links, candidate.at, candidate.at + 2)
        })
        .map(|candidate| candidate.at + 1)
        .collect()
}

fn definition_title_shields<'a>(
    input: &str,
    root: &'a AstNode<'a>,
    starts: &[usize],
) -> Vec<usize> {
    let hidden = indexed_ranges(excluded(input, root, starts));
    let paragraph_continuations: std::collections::HashSet<usize> = paragraph_lines(root)
        .into_iter()
        .flat_map(|(start, end)| start + 1..=end)
        .collect();
    let mut positions = Vec::new();
    for (line_number, (line, start)) in input
        .split_inclusive('\n')
        .scan(0usize, |at, line| {
            let start = *at;
            *at += line.len();
            Some((line, start))
        })
        .enumerate()
    {
        let body = super::super::gfm::block_start(line.trim_start(), true);
        let body_start = start + (body.as_ptr() as usize - line.as_ptr() as usize);
        let close = Some(body)
            .filter(|text| text.starts_with('[') && !text.starts_with("[^"))
            .and_then(super::super::gfm::closing_bracket)
            .filter(|&at| body.get(1..at).is_some_and(super::super::gfm::link_label))
            .filter(|&at| body.as_bytes().get(at + 1) == Some(&b':'))
            .map(|at| body_start + at);
        if let Some(close) = close
            && !paragraph_continuations.contains(&(line_number + 1))
            && !range_contains(&hidden, body_start, body_start)
        {
            let next_line = next_line_title_shield(input, close + 2)
                .filter(|&at| !range_contains(&hidden, at, at));
            if let Some(at) = next_line
                .or_else(|| invalid_title(input.as_bytes(), close + 2, true).then_some(body_start))
            {
                positions.push(at);
            }
        }
    }
    positions
}

/// Sorted ranges whose ends also include every preceding range's end.
fn indexed_ranges(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort_unstable();
    let mut max_end = 0;
    for (_, end) in &mut ranges {
        max_end = max_end.max(*end);
        *end = max_end;
    }
    ranges
}

fn range_contains(ranges: &[(usize, usize)], start: usize, end: usize) -> bool {
    let before = ranges.partition_point(|&(at, _)| at <= start);
    before
        .checked_sub(1)
        .and_then(|at| ranges.get(at))
        .is_some_and(|&(_, max_end)| max_end > end)
}

fn insert_shields(input: &str, mut positions: Vec<usize>) -> Option<String> {
    if positions.is_empty() {
        return None;
    }
    positions.sort_unstable();
    positions.dedup();
    let mut out = String::with_capacity(input.len() + positions.len());
    let mut from = 0;
    for at in positions {
        out.push_str(input.get(from..at)?);
        out.push('\\');
        from = at;
    }
    out.push_str(input.get(from..)?);
    Some(out)
}

/// Whether a destination is followed by a title with no unescaped closing
/// delimiter. A valid title may continue onto later lines.
fn invalid_title(b: &[u8], after_marker: usize, definition: bool) -> bool {
    let at = destination_end(b, after_marker);
    if !space(b.get(at)) || definition && matches!(b.get(at), Some(b'\n' | b'\r')) {
        return false;
    }
    let title = after_spaces(b, at);
    if definition
        && b.get(at..title)
            .is_some_and(|gap| gap.contains(&b'\n') || gap.contains(&b'\r'))
    {
        return false;
    }
    let close = match b.get(title) {
        Some(&q @ (b'"' | b'\'')) => q,
        Some(b'(') => b')',
        _ => return false,
    };
    let (end, escaped_close) = closing_title(b, title + 1, close);
    let Some(end) = end else {
        return escaped_close;
    };
    if !escaped_close {
        return false;
    }
    if definition {
        let mut tail = end + 1;
        while matches!(b.get(tail), Some(b' ' | b'\t')) {
            tail += 1;
        }
        !matches!(b.get(tail), None | Some(b'\n' | b'\r'))
    } else {
        b.get(after_spaces(b, end + 1)) != Some(&b')')
    }
}

/// A malformed title on the line after a valid definition leaves that
/// definition intact; only the title opener needs shielding from Comrak.
fn next_line_title_shield(input: &str, after_marker: usize) -> Option<usize> {
    let b = input.as_bytes();
    let mut end = destination_end(b, after_marker);
    while matches!(b.get(end), Some(b' ' | b'\t')) {
        end += 1;
    }
    if b.get(end) == Some(&b'\r') {
        end += 1;
    }
    if b.get(end) != Some(&b'\n') {
        return None;
    }
    let line = input.get(end + 1..)?.split('\n').next()?;
    let body = super::super::gfm::source_content(line);
    let at = end + 1 + (body.as_ptr() as usize - line.as_ptr() as usize);
    let close = match b.get(at) {
        Some(&q @ (b'"' | b'\'')) => q,
        Some(b'(') => b')',
        _ => return None,
    };
    let (closing, escaped) = closing_title(b, at + 1, close);
    (closing.is_none() && escaped).then_some(at)
}

fn destination_end(b: &[u8], after_marker: usize) -> usize {
    let mut at = after_spaces(b, after_marker);
    if b.get(at) == Some(&b'<') {
        at += 1;
        while let Some(&c) = b.get(at) {
            if c == b'>' {
                at += 1;
                break;
            }
            if c == b'\\' {
                at += 1;
            }
            at += 1;
        }
    } else {
        at = plain_destination_end(b, at);
    }
    at
}

fn plain_destination_end(b: &[u8], mut at: usize) -> usize {
    let mut depth = 0usize;
    while let Some(&c) = b.get(at) {
        if space(Some(&c)) || c == b')' && depth == 0 {
            break;
        }
        match c {
            b'\\' => at += 1,
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    at
}

fn closing_title(b: &[u8], mut at: usize, close: u8) -> (Option<usize>, bool) {
    let mut escaped_close = false;
    let end = loop {
        match b.get(at) {
            Some(b'\\') => {
                escaped_close |= b.get(at + 1) == Some(&close);
                at += 2;
            }
            Some(&c) if c == close => break Some(at),
            Some(b'\n') if b.get(at + 1) == Some(&b'\n') => break None,
            None => break None,
            _ => at += 1,
        }
    };
    (end, escaped_close)
}

fn shield_multiline_angles<'a>(input: &str, root: &'a AstNode<'a>) -> Option<Shielded> {
    let mut out = String::with_capacity(input.len());
    let mut positions = Vec::new();
    let mut previous = 0;
    for candidate in link_candidates(input, root) {
        if !candidate.eligible || candidate.at < previous {
            continue;
        }
        if angle_line_break_at(input.as_bytes(), candidate.at) {
            let before_paren = candidate.at + 1;
            out.push_str(input.get(previous..before_paren)?);
            positions.push(out.len());
            out.push('\\');
            previous = before_paren;
        }
    }
    if previous == 0 {
        return None;
    }
    out.push_str(input.get(previous..)?);
    Some(Shielded {
        text: out,
        positions,
    })
}

fn angle_line_break_at(b: &[u8], close_label: usize) -> bool {
    let mut at = close_label + 2;
    while matches!(b.get(at), Some(b' ' | b'\t' | b'\n')) {
        at += 1;
    }
    if b.get(at) != Some(&b'<') {
        return false;
    }
    let mut newline = false;
    at += 1;
    while let Some(&c) = b.get(at) {
        match c {
            b'>' => return newline,
            b'<' => return false,
            b'\n' => newline = true,
            b'\\' if b.get(at + 1) == Some(&b'\n') => {
                newline = true;
                at += 1;
            }
            b'\\' => at += 1,
            _ => {}
        }
        at += 1;
    }
    false
}

/// `input` with a backslash before each unmatched opener before a title, and the
/// offsets in `input` that took one, or `None`.
fn native_destinations<'a>(input: &str, root: &'a AstNode<'a>) -> Option<(String, Vec<usize>)> {
    let b = input.as_bytes();
    let mut insert = Vec::new();
    let mut scanned_end = 0;
    // An unclosed title can cover many later candidates on one line; remember failed spans by closer.
    let mut failed = FailedTitles::default();
    for candidate in link_candidates(input, root) {
        if candidate.at < scanned_end {
            continue;
        }
        let (open, end) = recovery_at(b, &candidate, &mut failed);
        scanned_end = end.max(candidate.at + 2);
        insert.extend(open);
    }
    if insert.is_empty() {
        return None;
    }
    insert.sort_unstable();
    insert.dedup();
    let mut out = String::with_capacity(input.len() + insert.len());
    let mut start = 0;
    for &at in &insert {
        out.push_str(input.get(start..at)?);
        out.push('\\');
        start = at;
    }
    out.push_str(input.get(start..)?);
    Some((out, insert))
}

/// Whether any `](` in the text, read as a candidate, would recover an opener. Exclusions and
/// label matching only drop candidates, so `false` spares the parse that finds them.
fn native_candidate(b: &[u8]) -> bool {
    let mut failed = FailedTitles::default();
    let mut at = find(b, 0);
    while let Some(start) = at {
        let candidate = Candidate {
            at: start,
            eligible: true,
        };
        let (open, end) = recovery_at(b, &candidate, &mut failed);
        if !open.is_empty() {
            return true;
        }
        // As the full scan does, a destination is read once: no candidate inside it restarts.
        at = find(b, end.max(start + 2));
    }
    false
}

fn find(b: &[u8], from: usize) -> Option<usize> {
    b.get(from..)?
        .windows(2)
        .position(|w| w == b"](")
        .map(|p| p + from)
}

const fn space(c: Option<&u8>) -> bool {
    matches!(c, Some(b' ' | b'\t' | b'\n' | b'\r'))
}

fn after_spaces(b: &[u8], mut at: usize) -> usize {
    while space(b.get(at)) {
        at += 1;
    }
    at
}

fn destination_openers(b: &[u8], at: usize) -> (Vec<usize>, usize) {
    let mut open = Vec::new();
    let mut end = after_spaces(b, at + 2);
    while let Some(&c) = b.get(end) {
        match c {
            // CommonMark escapes only ASCII punctuation; `\ ` ends the destination at its space.
            b'\\' if b.get(end + 1).is_some_and(u8::is_ascii_punctuation) => end += 1,
            b'(' => open.push(end),
            b')' => {
                if open.pop().is_none() {
                    break;
                }
            }
            b' ' | b'\t' | b'\n' | b'\r' => break,
            _ => {}
        }
        end += 1;
    }
    (open, end.min(b.len()))
}

fn closes_after_title(b: &[u8], end: usize, failed: &mut HashMap<u8, usize>) -> bool {
    let mut at = after_spaces(b, end);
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
    let closes = b.get(at) == Some(&close) && b.get(after_spaces(b, at + 1)) == Some(&b')');
    if !closes {
        failed.insert(close, at);
    }
    closes
}

/// Failed title spans by closer. Angle tails start further right than the titles of the
/// candidates inside them, so they keep their own.
#[derive(Default)]
struct FailedTitles {
    bare: HashMap<u8, usize>,
    angle: HashMap<u8, usize>,
}

/// The end of an angle destination opened at `start`, or `None` when it does not close on its line.
fn angle_end(b: &[u8], start: usize) -> Option<usize> {
    let mut at = start + 1;
    while let Some(&c) = b.get(at) {
        match c {
            b'>' => return Some(at + 1),
            b'<' | b'\n' | b'\r' => return None,
            b'\\' => at += 1,
            _ => {}
        }
        at += 1;
    }
    None
}

fn angle_closes(b: &[u8], angle: usize, failed: &mut HashMap<u8, usize>) -> bool {
    match b.get(angle) {
        Some(b')') => true,
        c => space(c) && closes_after_title(b, angle, failed),
    }
}

/// An angle destination is never recovered; one whose link fails hides no later link, as in 0.1.17.
fn recovery_at(b: &[u8], candidate: &Candidate, failed: &mut FailedTitles) -> (Vec<usize>, usize) {
    if !candidate.eligible {
        return (Vec::new(), candidate.at + 2);
    }
    if b.get(after_spaces(b, candidate.at + 2)) == Some(&b'<') {
        let end = angle_end(b, after_spaces(b, candidate.at + 2))
            .filter(|&angle| angle_closes(b, angle, &mut failed.angle))
            .unwrap_or(candidate.at + 2);
        return (Vec::new(), end);
    }
    let (open, end) = destination_openers(b, candidate.at);
    if open.is_empty() || end >= b.len() || b.get(end) == Some(&b')') {
        return (Vec::new(), end);
    }
    if closes_after_title(b, end, &mut failed.bare) {
        (open, end)
    } else {
        (Vec::new(), end)
    }
}

fn line_starts(input: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

fn offset(starts: &[usize], line: usize, column: usize) -> Option<usize> {
    starts
        .get(line.checked_sub(1)?)?
        .checked_add(column.checked_sub(1)?)
}

fn range(starts: &[usize], pos: Sourcepos) -> Option<(usize, usize)> {
    let start = offset(starts, pos.start.line, pos.start.column)?;
    let end = offset(starts, pos.end.line, pos.end.column)? + 1;
    Some((start, end))
}

/// The source ranges whose brackets are no link labels: code, raw HTML, math,
/// frontmatter and angle autolinks (carve-js `EXCLUDED`).
fn excluded<'a>(input: &str, root: &'a AstNode<'a>, starts: &[usize]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = root
        .descendants()
        .filter_map(|node| {
            let data = node.data.borrow();
            let hidden = match &data.value {
                NodeValue::Code(_)
                | NodeValue::CodeBlock(_)
                | NodeValue::HtmlBlock(_)
                | NodeValue::HtmlInline(_)
                | NodeValue::Math(_)
                | NodeValue::FrontMatter(_) => true,
                NodeValue::Link(_) => range(starts, data.sourcepos)
                    .and_then(|(s, _)| input.as_bytes().get(s))
                    .is_some_and(|&c| c == b'<'),
                _ => false,
            };
            if hidden {
                range(starts, data.sourcepos)
            } else {
                None
            }
        })
        .collect();
    out.sort_unstable();
    out
}

fn paragraph_lines<'a>(root: &'a AstNode<'a>) -> Vec<(usize, usize)> {
    root.descendants()
        .filter_map(|node| {
            let data = node.data.borrow();
            matches!(data.value, NodeValue::Paragraph)
                .then_some((data.sourcepos.start.line, data.sourcepos.end.line))
        })
        .collect()
}

#[derive(Default)]
struct Brackets {
    line: usize,
    labels: Vec<usize>,
    /// Each candidate with its label line and its own line.
    found: Vec<(Candidate, usize, usize)>,
}

impl Brackets {
    fn newline(&mut self) {
        self.line += 1;
    }

    /// Reads the visible byte at `at`; returns the next offset.
    fn visible(&mut self, b: &[u8], at: usize) -> usize {
        match b.get(at) {
            Some(b'\\') if b.get(at + 1) != Some(&b'\n') => return at + 2,
            Some(b'\n') => self.newline(),
            Some(b'[') => self.labels.push(self.line),
            Some(b']') => {
                let label = self.labels.pop();
                if let (Some(label_line), Some(b'(')) = (label, b.get(at + 1)) {
                    self.found.push((
                        Candidate {
                            at,
                            eligible: label_line == self.line,
                        },
                        label_line,
                        self.line,
                    ));
                }
            }
            _ => {}
        }
        at + 1
    }
}

/// Matches label brackets once, so recovery never scans unrelated text as a destination.
pub(super) fn link_candidates<'a>(input: &str, root: &'a AstNode<'a>) -> Vec<Candidate> {
    let starts = line_starts(input);
    let hidden = excluded(input, root, &starts);
    let b = input.as_bytes();
    let mut state = Brackets {
        line: 1,
        ..Brackets::default()
    };
    let mut next_hidden = 0;
    let mut at = 0;
    while at < b.len() {
        while hidden.get(next_hidden).is_some_and(|&(_, end)| end <= at) {
            next_hidden += 1;
        }
        match hidden.get(next_hidden).filter(|&&(s, _)| s <= at) {
            Some(&(start, end)) => {
                for skipped in at.max(start)..end.min(b.len()) {
                    if b.get(skipped) == Some(&b'\n') {
                        state.newline();
                    }
                }
                at = end;
            }
            None => at = state.visible(b, at),
        }
    }
    let found = state.found;
    let paragraphs = if found.iter().any(|(c, _, _)| !c.eligible) {
        paragraph_lines(root)
    } else {
        Vec::new()
    };
    found
        .into_iter()
        .map(|(mut c, label_line, at_line)| {
            if !c.eligible {
                c.eligible = paragraphs
                    .iter()
                    .any(|&(s, e)| s <= label_line && at_line <= e);
            }
            c
        })
        .collect()
}
