//! C2-W-138 locates a lost field in the source the formatter read.

use super::node::{descendants, kind, pointer, s, span};
use crate::api::{ByteRange, Entry};
use crate::ast::NodeKind;
use crate::block::shapes::{abbr_def, link_def};
use crate::view::V;
use std::collections::HashMap;

pub(super) fn locate(doc: V<'_>, source: &str, entries: &mut [Entry]) {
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

fn definition_ranges<'a>(doc: V<'a>, source: &str) -> HashMap<&'a str, ByteRange> {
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

fn field_range(node: V<'_>, field: &str, source: &str) -> Option<ByteRange> {
    let (start, end) = span(node)?;
    let raw = source.get(start..end)?;
    let value = match (kind(node), field) {
        (NodeKind::LinkReferenceDefinition, "href") => return destination(raw, start),
        (NodeKind::AbbreviationDef, "expansion") => return expansion(raw, start),
        (NodeKind::Comment | NodeKind::Code, "value") => s(node, field)?,
        // Code and raw blocks have a final LF even when their last line ends at EOF.
        (NodeKind::CodeBlock | NodeKind::RawBlock, "value") => {
            s(node, field)?.strip_suffix('\n')?
        }
        _ => return None,
    };
    let fenced = matches!(kind(node), NodeKind::CodeBlock | NodeKind::RawBlock)
        || s(node, "form") == Some("block");
    content(raw, value, start, fenced)
}

fn destination(raw: &str, mut base: usize) -> Option<ByteRange> {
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
            return Some(ByteRange::new(start, start + len));
        }
        base += physical.len();
    }
    None
}

// The expansion starts one space after the colon, before continuation lines are folded.
fn expansion(raw: &str, base: usize) -> Option<ByteRange> {
    let mut offset = base;
    for line in raw.split_inclusive('\n') {
        let marker = line.trim_start_matches([' ', '\t']);
        if let Some((key, _)) = abbr_def(marker) {
            let from = offset + line.len() - marker.len() + key.len() + 5;
            return Some(ByteRange::new(
                from,
                base + raw.trim_end_matches([' ', '\t']).len(),
            ));
        }
        offset += line.len();
    }
    None
}

fn content(raw: &str, value: &str, base: usize, fenced: bool) -> Option<ByteRange> {
    if value.is_empty() {
        return None;
    }
    let source = crate::source::Source::new(raw);
    let mut physical = source.text().split_inclusive('\n').scan(0, |offset, raw| {
        let start = *offset;
        *offset += raw.len();
        Some((start, raw.lines().next().unwrap_or("")))
    });
    if fenced {
        physical.find(|(_, line)| {
            let opener = line.trim_start_matches([' ', '>', '\t']);
            opener.starts_with("```") || opener.starts_with("%%%")
        })?;
    }
    let mut parts = value.split('\n');
    let first = parts.next()?;
    let (offset, line) = physical.next()?;
    let start = offset + line.strip_suffix(first)?.len();
    let mut end = start + first.len();
    for part in parts {
        let (offset, line) = physical.next()?;
        let at = if fenced {
            line.strip_suffix(part)?.len()
        } else {
            line.find(part)?
        };
        end = offset + at + part.len();
    }
    Some(ByteRange::new(
        base + source.original_offset(start),
        base + source.original_offset(end),
    ))
}
