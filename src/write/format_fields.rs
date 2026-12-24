//! C2-W-138 locates a lost field in the source the formatter read.

use super::node::{descendants, kind, pointer, s, span};
use crate::api::{ByteRange, Entry};
use crate::ast::NodeKind;
use crate::block::line::Cursor;
use crate::block::shapes::{abbr_def, link_def, list_marker};
use crate::view::V;
use crate::write::grammar::{self, byte, ch};
use std::collections::HashMap;

pub(crate) fn locate(doc: V<'_>, source: &[u8], entries: &mut [Entry]) {
    let mut definitions = None;
    for entry in entries.iter_mut().filter(|e| e.code == "field-unspellable") {
        let Some((path, field)) = entry.path.as_deref().and_then(|p| p.rsplit_once('/')) else {
            continue;
        };
        let Some(node) = pointer(doc, path) else {
            continue;
        };
        let range = match (kind(node), field) {
            (NodeKind::Link, "href") | (NodeKind::Image, "src") => s(node, "key").and_then(|key| {
                definitions
                    .get_or_insert_with(|| definition_ranges(doc, source))
                    .get(key)
                    .copied()
            }),
            _ => field_range(node, field, source),
        };
        if range.is_some() {
            entry.range = range;
        }
    }
}

fn definition_ranges<'a>(doc: V<'a>, source: &[u8]) -> HashMap<&'a str, ByteRange> {
    let mut nodes = Vec::new();
    descendants(doc, &mut nodes);
    let mut ranges = HashMap::new();
    for node in nodes {
        if kind(node) == NodeKind::LinkReferenceDefinition
            && let Some(key) = s(node, "key")
            && let Some(range) = field_range(node, "href", source)
        {
            ranges.entry(key).or_insert(range);
        }
    }
    ranges
}

fn field_range(node: V<'_>, field: &str, source: &[u8]) -> Option<ByteRange> {
    let (start, end) = span(node)?;
    let source = crate::source::Source::from_bytes(source.get(start..end)?);
    let (from, to) = field_offsets(node, field, source.text())?;
    Some(ByteRange::new(
        start + source.original_offset(from),
        start + source.original_offset(to),
    ))
}

fn field_offsets(node: V<'_>, field: &str, raw: &str) -> Option<(usize, usize)> {
    let value = match (kind(node), field) {
        (NodeKind::LinkReferenceDefinition, "href") => return destination(raw),
        (NodeKind::AbbreviationDef, "expansion") => return expansion(raw),
        (NodeKind::ListItem, "task") => return task_box(raw),
        (
            NodeKind::Comment
            | NodeKind::Code
            | NodeKind::LiteralInline
            | NodeKind::Math
            | NodeKind::RawInline,
            "value",
        ) => s(node, field)?,
        // Code and raw blocks have a final LF even when their last line ends at EOF.
        (NodeKind::CodeBlock | NodeKind::RawBlock | NodeKind::Frontmatter, "value") => {
            s(node, field)?.strip_suffix('\n')?
        }
        _ => return None,
    };
    let fenced = matches!(
        kind(node),
        NodeKind::CodeBlock | NodeKind::RawBlock | NodeKind::Frontmatter
    ) || s(node, "form") == Some("block");
    let raw = if kind(node) == NodeKind::Comment && s(node, "form") == Some("line") {
        raw.trim_end_matches([' ', '\t'])
    } else {
        raw
    };
    content_offsets(raw, value, fenced)
}

fn destination(raw: &str) -> Option<(usize, usize)> {
    let mut base = 0;
    for physical in raw.split_inclusive('\n') {
        let line = physical
            .strip_suffix("\r\n")
            .or_else(|| physical.strip_suffix('\n'))
            .unwrap_or(physical);
        let marker = line.trim_start_matches([' ', '\t']);
        if let Some(def) = link_def(marker) {
            let tail = marker.get(def.label.len() + 3..)?.trim_start_matches(' ');
            let start = base + line.len() - tail.len();
            let len = tail.find([' ', '\t']).unwrap_or(tail.len());
            return Some((start, start + len));
        }
        base += physical.len();
    }
    None
}

// The expansion starts one space after the colon, before continuation lines are folded.
fn expansion(raw: &str) -> Option<(usize, usize)> {
    let mut offset = 0;
    for line in raw.split_inclusive('\n') {
        let marker = line.trim_start_matches([' ', '\t']);
        if let Some((key, _)) = abbr_def(marker) {
            let from = offset + line.len() - marker.len() + key.len() + 5;
            return Some((from, raw.trim_end_matches([' ', '\t']).len()));
        }
        offset += line.len();
    }
    None
}

/// C2-B-046: the brackets of the task box behind the marker that starts `raw`.
fn task_box(raw: &str) -> Option<(usize, usize)> {
    let marker = list_marker(&Cursor::new(raw.split('\n').next()?, 0))?;
    marker.task?;
    // The content starts one space behind the box.
    let end = marker.content.checked_sub(1)?;
    Some((end.checked_sub("[x]".len())?, end))
}

fn body_start(text: &str) -> Option<usize> {
    let mut offset = 0;
    for physical in text.split_inclusive('\n') {
        let line = physical.lines().next()?;
        let opener = line.trim_start_matches([' ', ch::QUOTE, '\t']);
        if opener.starts_with(grammar::COMMENT_FENCE.prefix) {
            let tail = opener
                .trim_start_matches(char::from(grammar::COMMENT_FENCE.mark))
                .trim_start_matches([' ', '\t']);
            if !tail.is_empty() {
                return Some(offset + line.len() - tail.len());
            }
        }
        offset += physical.len();
        if opener.starts_with(grammar::CODE_FENCE.prefix)
            || opener.starts_with(grammar::COMMENT_FENCE.prefix)
            || opener.starts_with(grammar::FRONTMATTER)
        {
            return Some(offset);
        }
    }
    None
}

fn inline_end(raw: &str, line: &str, last: &str) -> Option<usize> {
    let opener = raw.trim_start_matches([ch::LITERAL, ch::MATH]);
    let n = opener.bytes().take_while(|&b| b == byte::TICK).count();
    let body = if n == 0 {
        line.split_once(grammar::COMMENT_CLOSE)?.0
    } else {
        line.get(..closing_run(line, n)?)?
    };
    let body = if n == 0 || last.ends_with(ch::TICK) {
        body.strip_suffix(' ').unwrap_or(body)
    } else {
        body
    };
    body.ends_with(last).then_some(body.len())
}

fn closing_run(line: &str, length: usize) -> Option<usize> {
    let mut rest = line;
    while let Some(at) = rest.find(ch::TICK) {
        let run = rest.get(at..)?;
        rest = run.trim_start_matches(ch::TICK);
        if run.len() - rest.len() == length {
            return Some(line.len() - run.len());
        }
    }
    None
}

fn content_offsets(raw: &str, value: &str, fenced: bool) -> Option<(usize, usize)> {
    let mut offset = if fenced { body_start(raw)? } else { 0 };
    let mut physical = raw.get(offset..)?.split_inclusive('\n');
    let mut parts = value.split('\n');
    let first = parts.next()?;
    let mut current = physical.next()?;
    let start = offset + prefix_len(current, first, fenced)?;
    let mut end = start + first.len();
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        offset += current.len();
        current = physical.next()?;
        let line = current.lines().next()?;
        end = offset
            + if fenced || parts.peek().is_some() {
                prefix_len(current, part, fenced)? + part.len()
            } else {
                inline_end(raw, line, part)?
            };
    }
    Some((start, end))
}

fn prefix_len(physical: &str, value: &str, fenced: bool) -> Option<usize> {
    let line = physical.lines().next()?;
    let body = if fenced {
        line
    } else {
        line.trim_end_matches([' ', '\t'])
    };
    Some(body.strip_suffix(value)?.len())
}
