//! Comrak 0.55 stops all emphasis processing of a block at a `~` closer whose
//! nearest `~` opener has the other length; cmark-gfm leaves that closer as
//! text and goes on (carve-rs#5022). Such a closer can close but not open, so
//! escaping it in the source reads exactly as cmark-gfm does. Each round
//! escapes every closer the `~` stack of a block predicts comrak stops at and
//! parses again, until a reading stops nowhere.

use comrak::nodes::{Node, NodeValue};

/// A guard against superlinear rereads; a round frees every stopping closer
/// the tilde stack predicts, so one round is the usual count.
const ROUNDS: usize = 64;

#[derive(Clone, Copy)]
struct Run {
    at: usize,
    len: usize,
    open: bool,
    close: bool,
}

/// The tree of `input` with every stopping `~` closer escaped, and the
/// escaped input it was read from; `None` when comrak stopped nowhere.
pub(super) fn reread<'a>(
    arena: &'a comrak::Arena<'a>,
    mut root: Node<'a>,
    input: &str,
    options: &comrak::Options<'_>,
) -> Option<(Node<'a>, String)> {
    let mut text: Option<String> = None;
    for _ in 0..ROUNDS {
        let current = text.as_deref().unwrap_or(input);
        let found = stops(root, current);
        if found.is_empty() {
            break;
        }
        let next = escaped(current, &found);
        root = comrak::parse_document(arena, &next, options);
        text = Some(next);
    }
    text.map(|text| (root, text))
}

fn escaped(text: &str, runs: &[Run]) -> String {
    let mut out = String::with_capacity(text.len() + runs.len() * 2);
    let mut from = 0;
    for run in runs {
        out.push_str(text.get(from..run.at).unwrap_or(""));
        out.push_str(&"\\~".repeat(run.len));
        from = run.at + run.len;
    }
    out.push_str(text.get(from..).unwrap_or(""));
    out
}

/// The stopping closers of every block, in source order.
fn stops(root: Node<'_>, input: &str) -> Vec<Run> {
    let mut starts = vec![0];
    starts.extend(input.match_indices('\n').map(|(at, _)| at + 1));
    let mut found = Vec::new();
    for block in root.descendants().filter(|node| {
        matches!(
            node.data.borrow().value,
            NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell
        )
    }) {
        block_stops(&literal_runs(block, input, &starts), &mut found);
    }
    found.sort_by_key(|run| run.at);
    found.dedup_by_key(|run| run.at);
    found
}

/// The `~` delimiter runs left as text in the block, outside links.
fn literal_runs(block: Node<'_>, input: &str, starts: &[usize]) -> Vec<Run> {
    let mut runs = Vec::new();
    for node in block.children() {
        let data = node.data.borrow();
        let NodeValue::Text(text) = &data.value else {
            continue;
        };
        if !text.contains('~') {
            continue;
        }
        let pos = data.sourcepos;
        let start = starts
            .get(pos.start.line.wrapping_sub(1))
            .map(|line| line + pos.start.column.saturating_sub(1));
        let end = starts
            .get(pos.end.line.wrapping_sub(1))
            .map(|line| line + pos.end.column);
        if let (Some(start), Some(end)) = (start, end) {
            source_runs(input, start, end.min(input.len()), &mut runs);
        }
    }
    runs
}

fn source_runs(input: &str, start: usize, end: usize, runs: &mut Vec<Run>) {
    let bytes = input.as_bytes();
    let mut at = start;
    while at < end {
        if bytes.get(at) != Some(&b'~') {
            at += 1;
            continue;
        }
        let slashes = bytes.get(..at).unwrap_or_default();
        if slashes.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1 {
            at += 1;
            continue;
        }
        let rest = bytes.get(at..end).unwrap_or_default();
        let len = rest.iter().take_while(|&&b| b == b'~').count();
        if len <= 2 {
            let before = input.get(..at).and_then(|s| s.chars().next_back());
            let after = input.get(at + len..).and_then(|s| s.chars().next());
            runs.push(Run {
                at,
                len,
                open: flanks(after, before),
                close: flanks(before, after),
            });
        }
        at += len;
    }
}

/// Left-flanking reads `flanks(after, before)`, right-flanking `flanks(before, after)`.
fn flanks(inner: Option<char>, outer: Option<char>) -> bool {
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let punct = |c: Option<char>| {
        c.is_some_and(|c| {
            c.is_ascii_punctuation()
                || (!c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace())
        })
    };
    !space(inner) && (!punct(inner) || space(outer) || punct(outer))
}

/// The closers comrak stops at once the ones before them are freed: a run
/// that closes but cannot open, whose nearest opener the multiple-of-three
/// rule does not skip has the other length. A same-length pair closes as
/// comrak would close it, dropping the openers between.
fn block_stops(runs: &[Run], found: &mut Vec<Run>) {
    let mut openers: Vec<Run> = Vec::new();
    for &run in runs {
        if run.close {
            let nearest = openers
                .iter()
                .rposition(|o| !((run.open || o.close) && (o.len + run.len) % 3 == 0));
            match nearest.and_then(|at| openers.get(at).map(|o| (at, o.len))) {
                Some((at, len)) if len == run.len => {
                    openers.truncate(at);
                    continue;
                }
                Some(_) if !run.open => {
                    found.push(run);
                    continue;
                }
                _ => {}
            }
        }
        if run.open {
            openers.push(run);
        }
    }
}
