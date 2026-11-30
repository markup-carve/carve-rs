//! The 0.1 recovery of an inline link or image whose destination holds an
//! unmatched `(` before its title (carve#7054): `[a](/x( "t")` is a link to
//! `/x(` titled `t`. Each unmatched opener gets a backslash before comrak
//! reads the input, as carve-js `recoverNativeDestinations` does.

use super::angles;
use comrak::nodes::{AstNode, NodeValue, Sourcepos};
use std::collections::HashMap;

pub(super) struct Candidate {
    pub(super) at: usize,
    pub(super) eligible: bool,
    /// The offset of the line that holds the `](`.
    pub(super) line_start: usize,
}

/// The recovered input, and the offsets in it where an angle edit joined two lines.
pub(super) struct Recovered {
    pub(super) text: String,
    pub(super) joined: Vec<usize>,
}

/// `input` with the recovered destinations spelled so comrak reads them, or `None`.
pub(super) fn recover_destinations(
    input: &str,
    options: &comrak::Options<'_>,
) -> Option<Recovered> {
    let maybe_native = native_candidate(input.as_bytes());
    let maybe_angle = input.contains("](") && input.contains("\\\n");
    if !maybe_native && !maybe_angle {
        return None;
    }
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, input, options);
    let angled = if maybe_angle {
        recover_angles(input, root, options)
    } else {
        None
    };
    let first = angled.as_ref().map_or(input, |r| r.text.as_str());
    if !native_candidate(first.as_bytes()) {
        return angled;
    }
    let reparsed = comrak::Arena::new();
    let root = if angled.is_some() {
        comrak::parse_document(&reparsed, first, options)
    } else {
        root
    };
    let Some((text, inserted)) = native_destinations(first, root) else {
        return angled;
    };
    let joined = angled.map_or_else(Vec::new, |a| {
        a.joined
            .iter()
            .map(|&at| at + inserted.partition_point(|&i| i < at))
            .collect()
    });
    Some(Recovered { text, joined })
}

fn recover_angles<'a>(
    input: &str,
    root: &'a AstNode<'a>,
    options: &comrak::Options<'_>,
) -> Option<Recovered> {
    let edits = angles::multiline_angles(input, root);
    if edits.is_empty() {
        return None;
    }
    let edited = angles::apply(input, &edits)?;
    let arena = comrak::Arena::new();
    let parsed = comrak::parse_document(&arena, &edited, options);
    let all = edits.len();
    let kept = angles::keep_parsed(edits, parsed, &edited);
    if kept.is_empty() {
        return None;
    }
    let joined = angles::joined(&kept);
    let text = if kept.len() == all {
        edited
    } else {
        angles::apply(input, &kept)?
    };
    Some(Recovered { text, joined })
}

/// `input` with a backslash before each unmatched opener before a title, and the
/// offsets in `input` that took one, or `None`.
fn native_destinations<'a>(input: &str, root: &'a AstNode<'a>) -> Option<(String, Vec<usize>)> {
    let b = input.as_bytes();
    let mut insert = Vec::new();
    let mut scanned_end = 0;
    // An unclosed title can cover many later candidates on one line; remember failed spans by closer.
    let mut failed: HashMap<u8, usize> = HashMap::new();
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
    let mut failed = HashMap::new();
    let mut at = find(b, 0);
    while let Some(start) = at {
        let candidate = Candidate {
            at: start,
            eligible: true,
            line_start: 0,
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
            b'\\' => end += 1,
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

fn recovery_at(
    b: &[u8],
    candidate: &Candidate,
    failed: &mut HashMap<u8, usize>,
) -> (Vec<usize>, usize) {
    if !candidate.eligible {
        return (Vec::new(), candidate.at + 2);
    }
    let (open, end) = destination_openers(b, candidate.at);
    if open.is_empty() || end >= b.len() || b.get(end) == Some(&b')') {
        return (Vec::new(), end);
    }
    if closes_after_title(b, end, failed) {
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
    line_start: usize,
    labels: Vec<usize>,
    /// Each candidate with its label line and its own line.
    found: Vec<(Candidate, usize, usize)>,
}

impl Brackets {
    fn newline(&mut self, at: usize) {
        self.line += 1;
        self.line_start = at + 1;
    }

    /// Reads the visible byte at `at`; returns the next offset.
    fn visible(&mut self, b: &[u8], at: usize) -> usize {
        match b.get(at) {
            Some(b'\\') if b.get(at + 1) != Some(&b'\n') => return at + 2,
            Some(b'\n') => self.newline(at),
            Some(b'[') => self.labels.push(self.line),
            Some(b']') => {
                let label = self.labels.pop();
                if let (Some(label_line), Some(b'(')) = (label, b.get(at + 1)) {
                    self.found.push((
                        Candidate {
                            at,
                            eligible: label_line == self.line,
                            line_start: self.line_start,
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
                        state.newline(skipped);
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
