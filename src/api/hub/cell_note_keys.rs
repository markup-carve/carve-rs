//! GFM reads `\|` in a table cell as `|` before the cell's inlines, so a note
//! reference there misses a definition that spells the pipe `\|` in its label
//! (carve#7255, carve-js `editFootnotes`). Both labels take a stand-in of the
//! same byte length for the escaped pipe; [`settle`] puts it back.

use comrak::nodes::{AstNode, NodeValue};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Two UTF-8 bytes each, the length of `\|`; the first one the input lacks.
const KEYS: [char; 4] = ['\u{a6}', '\u{a7}', '\u{b6}', '\u{a4}'];

static CELL_NOTE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[\^([^\]\n]*\\\|[^\]\n]*)\]").ok());
static BARE_NOTE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[\^([^\]\n]*\|[^\]\n]*)\]").ok());
static PREFIX_NOTE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[\^([^\]\n]*?)(\\?\|[^\]\n]*)\](:?)").ok());

/// Comrak rejects some GFM labels before the table reader can pair them.
/// Spell non-ASCII and whitespace prefix scalars as encoded label bytes in
/// definitions and escaped-pipe references, retaining a literal encoded key.
pub(super) fn encode_prefixes(input: &str) -> Option<String> {
    let pattern = PREFIX_NOTE.as_ref()?;
    let mut out = String::with_capacity(input.len());
    let mut from = 0;
    let mut changed = false;
    for found in pattern.captures_iter(input) {
        let (Some(whole), Some(prefix), Some(pipe), Some(colon)) =
            (found.get(0), found.get(1), found.get(2), found.get(3))
        else {
            continue;
        };
        if !pipe.as_str().starts_with("\\|") && colon.as_str() != ":" {
            continue;
        }
        if !prefix
            .as_str()
            .chars()
            .any(|ch| !ch.is_ascii() || ch.is_whitespace())
        {
            continue;
        }
        out.push_str(input.get(from..whole.start()).unwrap_or_default());
        out.push_str("[^");
        for ch in prefix.as_str().chars() {
            if !ch.is_ascii() || ch.is_whitespace() {
                super::destinations::percent_encode(&mut out, ch);
            } else {
                out.push(ch);
            }
        }
        out.push_str("%7C");
        out.push_str(
            pipe.as_str()
                .strip_prefix("\\|")
                .or_else(|| pipe.as_str().strip_prefix('|'))
                .unwrap_or_default(),
        );
        out.push(']');
        out.push_str(colon.as_str());
        from = whole.end();
        changed = true;
    }
    if !changed {
        return None;
    }
    out.push_str(input.get(from..).unwrap_or_default());
    Some(out)
}

/// Byte ranges of the input.
type Ranges = Vec<(usize, usize)>;

fn line_starts(input: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect()
}

fn offset(starts: &[usize], line: usize, column: usize) -> Option<usize> {
    Some(starts.get(line.checked_sub(1)?)? + column.checked_sub(1)?)
}

/// The byte ranges of the code spans of `text` (carve-js `codeSpans`).
fn code_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes.get(at) != Some(&b'`') {
            at += 1;
            continue;
        }
        let mut end = at + 1;
        while bytes.get(end) == Some(&b'`') {
            end += 1;
        }
        let run = end - at;
        let fence = text.get(at..end).unwrap_or_default();
        let mut from = end;
        let close = loop {
            let Some(found) = text.get(from..).and_then(|t| t.find(fence)) else {
                break None;
            };
            let close = from + found;
            let before = close.checked_sub(1).and_then(|b| bytes.get(b));
            if before == Some(&b'`') || bytes.get(close + run) == Some(&b'`') {
                from = close + run;
                continue;
            }
            break Some(close);
        };
        match close {
            Some(close) => {
                spans.push((at, close + run));
                at = close + run;
            }
            None => at = end,
        }
    }
    spans
}

/// The labels of the note definitions and the ranges of the table cells.
fn read(input: &str, options: &comrak::Options<'_>) -> (Ranges, Ranges) {
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, input, options);
    let starts = line_starts(input);
    let mut cells = Vec::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        if !matches!(data.value, NodeValue::TableCell) {
            continue;
        }
        let pos = data.sourcepos;
        let start = offset(&starts, pos.start.line, pos.start.column);
        let end = offset(&starts, pos.end.line, pos.end.column).map(|e| e + 1);
        if let (Some(s), Some(e)) = (start, end)
            && s < e
        {
            cells.push((s, e.min(input.len())));
        }
    }
    (super::note_definition_labels(input, root), cells)
}

/// The input with the escaped pipes of each matched label pair swapped for a key.
pub(super) fn rewrite(
    input: &str,
    options: &comrak::Options<'_>,
) -> Option<(String, char, HashSet<String>, HashMap<String, String>)> {
    if !options.extension.footnotes || !input.contains("[^") || !input.contains("\\|") {
        return None;
    }
    let key = KEYS.into_iter().find(|&k| !input.contains(k))?;
    let pattern = CELL_NOTE.as_ref()?;
    let (defs, cells) = read(input, options);
    let encoded_labels = defs
        .iter()
        .filter_map(|&(start, end)| {
            let label = input.get(start..end)?;
            let prefix = label.split_once("\\|")?.0;
            (prefix
                .chars()
                .any(|ch| !ch.is_ascii() || ch.is_whitespace())
                || prefix.contains('%'))
            .then(|| crate::api::gfm::label_key(label))
        })
        .collect();
    let literal_labels = defs
        .iter()
        .filter_map(|&(start, end)| {
            let label = input.get(start..end)?;
            if label.contains("\\|") || !label.contains('%') || label.is_ascii() {
                return None;
            }
            let mut id = String::new();
            for ch in label.chars() {
                if ch.is_ascii() {
                    id.push(ch);
                } else {
                    super::destinations::percent_encode(&mut id, ch);
                }
            }
            Some((id, label.to_owned()))
        })
        .collect();
    let mut ranges = Vec::new();
    for (start, end) in cells {
        if let Some(content) = input.get(start..end) {
            cell_ranges(input, pattern, &defs, start, content, &mut ranges);
        }
    }
    if ranges.is_empty() {
        return None;
    }
    add_bare_references(input, &defs, &mut ranges);
    ranges.sort_unstable();
    ranges.dedup();
    Some((
        swapped(input, &ranges, key),
        key,
        encoded_labels,
        literal_labels,
    ))
}

fn add_bare_references(input: &str, defs: &Ranges, ranges: &mut Ranges) {
    let Some(pattern) = BARE_NOTE.as_ref() else {
        return;
    };
    let changed: Vec<String> = defs
        .iter()
        .filter(|range| ranges.contains(range))
        .map(|&(start, end)| crate::api::gfm::label_key(input.get(start..end).unwrap_or_default()))
        .collect();
    let spans = code_spans(input);
    for found in pattern.captures_iter(input) {
        let (Some(whole), Some(label)) = (found.get(0), found.get(1)) else {
            continue;
        };
        let range = (label.start(), label.end());
        if defs.contains(&range)
            || spans
                .iter()
                .any(|&(start, end)| whole.start() >= start && whole.start() < end)
        {
            continue;
        }
        if changed.contains(&crate::api::gfm::label_key(label.as_str())) {
            ranges.push(range);
        }
    }
}

/// The label of each reference in the cell `content` at `start` that only a
/// definition spelling `\|` matches, and that definition's label.
fn cell_ranges(
    input: &str,
    pattern: &Regex,
    defs: &[(usize, usize)],
    start: usize,
    content: &str,
    ranges: &mut Ranges,
) {
    let spans = code_spans(content);
    let key_of =
        |&(s, e): &(usize, usize)| crate::api::gfm::label_key(input.get(s..e).unwrap_or_default());
    for found in pattern.captures_iter(content) {
        let (Some(whole), Some(raw)) = (found.get(0), found.get(1)) else {
            continue;
        };
        if spans
            .iter()
            .any(|&(s, e)| whole.start() >= s && whole.start() < e)
        {
            continue;
        }
        let decoded = crate::api::gfm::label_key(&raw.as_str().replace("\\|", "|"));
        // A bare-pipe definition normally pairs without a rewrite. Protect
        // it when another definition spells the pipe as percent-encoded text:
        // their HTML ids otherwise collapse to the same key.
        if let Some(&bare) = defs.iter().find(|d| key_of(d) == decoded) {
            let encoded = crate::api::gfm::label_key(&decoded.replace('|', "%7C"));
            let alternate = decoded.split_once('|').map(|(prefix, suffix)| {
                crate::api::gfm::label_key(&format!(
                    "{}%7C{suffix}",
                    crate::api::gfm::percent_decode(prefix)
                ))
            });
            if defs.iter().any(|d| {
                key_of(d) == encoded || alternate.as_ref().is_some_and(|key| key_of(d) == *key)
            }) {
                ranges.push((start + raw.start(), start + raw.end()));
                ranges.push(bare);
            }
            continue;
        }
        let fold = crate::api::gfm::label_key(raw.as_str());
        if let Some(&def) = defs.iter().find(|d| key_of(d) == fold) {
            ranges.push((start + raw.start(), start + raw.end()));
            ranges.push(def);
        }
    }
}

/// `input` with `\|` swapped for `key` inside each of the sorted `ranges`.
fn swapped(input: &str, ranges: &[(usize, usize)], key: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut from = 0;
    for &(start, end) in ranges {
        if start < from {
            continue;
        }
        out.push_str(input.get(from..start).unwrap_or_default());
        let label = input.get(start..end).unwrap_or_default();
        let changed = if label.contains("\\|") {
            label.replace("\\|", &key.to_string())
        } else {
            label.replace('|', &key.to_string())
        };
        out.push_str(&changed);
        from = end;
    }
    out.push_str(input.get(from..).unwrap_or_default());
    out
}

/// Puts the escaped pipe back into the note names, and a bare pipe into text.
pub(super) fn settle<'a>(root: &'a AstNode<'a>, key: char) {
    for node in root.descendants() {
        match &mut node.data.borrow_mut().value {
            NodeValue::FootnoteReference(note) if note.name.contains(key) => {
                note.name = note.name.replace(key, "\\|");
            }
            NodeValue::FootnoteDefinition(def) if def.name.contains(key) => {
                def.name = def.name.replace(key, "\\|");
            }
            NodeValue::Text(text) if text.contains(key) => {
                *text = text.replace(key, "|").into();
            }
            _ => {}
        }
    }
}
