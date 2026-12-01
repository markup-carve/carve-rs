//! Comrak 0.55 caches the last backtick run of each length once an opener has
//! scanned to the end of a block, but every later scan writes the runs it
//! passes back into that cache, so it can move backwards. An opener after a
//! code span then finds the cache behind it and stays text where `CommonMark`
//! pairs it (`carve-rs#5079`). Comrak reads correctly up to the first such
//! opener, so each round escapes the unmatched openers, which never open, and
//! parses again with the cache unset.

use comrak::nodes::{Node, NodeValue};

/// Comrak never scans for a closer of a longer opener.
const MAX_TICKS: usize = 80;

/// A guard; each round escapes at least the unmatched runs before the first
/// skipped opener of a block, each the last of its length, so a block needs
/// at most one round per length.
const ROUNDS: usize = MAX_TICKS + 2;

#[derive(Clone, Copy)]
struct Run {
    at: usize,
    len: usize,
}

/// The tree of `input` with the unmatched openers before every skipped one
/// escaped, and the escaped input it was read from; `None` when comrak
/// skipped no opener.
pub(super) fn reread<'a>(
    arena: &'a comrak::Arena<'a>,
    mut root: Node<'a>,
    input: &str,
    options: &comrak::Options<'_>,
) -> Option<(Node<'a>, String)> {
    let mut text: Option<String> = None;
    for _ in 0..ROUNDS {
        let current = text.as_deref().unwrap_or(input);
        let found = unmatched(root, current);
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
    let mut out = String::with_capacity(text.len() + runs.iter().map(|r| r.len).sum::<usize>());
    let mut from = 0;
    for run in runs {
        out.push_str(text.get(from..run.at).unwrap_or(""));
        out.push_str(&"\\`".repeat(run.len));
        from = run.at + run.len;
    }
    out.push_str(text.get(from..).unwrap_or(""));
    out
}

/// Per block with a skipped opener, the unmatched openers comrak read
/// correctly. A skipped opener opens a code span up to its closer, and comrak
/// may misread the runs inside it, so those wait for the next round.
fn unmatched(root: Node<'_>, input: &str) -> Vec<Run> {
    let mut starts = vec![0];
    starts.extend(input.match_indices('\n').map(|(at, _)| at + 1));
    let mut found: Vec<Run> = Vec::new();
    for block in root.descendants().filter(|node| {
        matches!(
            node.data.borrow().value,
            NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell
        )
    }) {
        let openers = literal_openers(block, input, &starts);
        let Some(first) = openers.first() else {
            continue;
        };
        let Some((_, end)) = span(block, &starts) else {
            continue;
        };
        let by_len = runs_by_len(input, first.at, end.min(input.len()));
        let closer = |run: &Run| {
            let at = by_len.get(run.len)?;
            at.get(at.partition_point(|&p| p <= run.at)).copied()
        };
        if openers.iter().all(|run| closer(run).is_none()) {
            continue;
        }
        let mut reach = None;
        for run in &openers {
            if reach.is_some_and(|close| run.at <= close) {
                continue;
            }
            match closer(run) {
                Some(close) => reach = Some(close),
                None => found.push(*run),
            }
        }
    }
    found.sort_by_key(|run| run.at);
    found.dedup_by_key(|run| run.at);
    found
}

/// Byte range of a node's source positions.
fn span(node: Node<'_>, starts: &[usize]) -> Option<(usize, usize)> {
    let pos = node.data.borrow().sourcepos;
    let start = starts
        .get(pos.start.line.wrapping_sub(1))
        .map(|line| line + pos.start.column.saturating_sub(1))?;
    let end = starts
        .get(pos.end.line.wrapping_sub(1))
        .map(|line| line + pos.end.column)?;
    Some((start, end))
}

/// The backtick runs comrak tried as openers and left as text, in source
/// order. A run under an autolink is URL text: escaping it would change the
/// destination.
fn literal_openers(block: Node<'_>, input: &str, starts: &[usize]) -> Vec<Run> {
    let mut runs = Vec::new();
    for node in block.descendants() {
        let data = node.data.borrow();
        let NodeValue::Text(text) = &data.value else {
            continue;
        };
        if !text.contains('`') || in_autolink(node, input, starts) {
            continue;
        }
        if let Some((start, end)) = span(node, starts) {
            opener_runs(input, start, end.min(input.len()), &mut runs);
        }
    }
    runs.sort_by_key(|run| run.at);
    runs.dedup_by_key(|run| run.at);
    runs
}

fn in_autolink(node: Node<'_>, input: &str, starts: &[usize]) -> bool {
    node.parent().is_some_and(|parent| {
        matches!(parent.data.borrow().value, NodeValue::Link(_))
            && span(parent, starts)
                .is_some_and(|(start, _)| input.as_bytes().get(start) != Some(&b'['))
    })
}

/// Runs an opener can start: a backslash escapes the first tick only.
fn opener_runs(input: &str, start: usize, end: usize, runs: &mut Vec<Run>) {
    let bytes = input.as_bytes();
    let mut at = start;
    while at < end {
        if bytes.get(at) != Some(&b'`') {
            at += 1;
            continue;
        }
        let slashes = bytes.get(..at).unwrap_or_default();
        if slashes.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1 {
            at += 1;
            continue;
        }
        let rest = bytes.get(at..end).unwrap_or_default();
        let len = rest.iter().take_while(|&&b| b == b'`').count();
        if len <= MAX_TICKS {
            runs.push(Run { at, len });
        }
        at += len;
    }
}

/// The starts of the raw runs of each length in `start..end`, ascending;
/// closers count every tick, escaped or not.
fn runs_by_len(input: &str, start: usize, end: usize) -> Vec<Vec<usize>> {
    let mut by_len = vec![Vec::new(); MAX_TICKS + 1];
    let bytes = input.as_bytes().get(start..end).unwrap_or_default();
    let mut at = 0;
    while at < bytes.len() {
        if bytes.get(at) != Some(&b'`') {
            at += 1;
            continue;
        }
        let len = bytes
            .get(at..)
            .unwrap_or_default()
            .iter()
            .take_while(|&&b| b == b'`')
            .count();
        if let Some(list) = by_len.get_mut(len) {
            list.push(start + at);
        }
        at += len;
    }
    by_len
}
