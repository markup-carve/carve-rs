//! Source line recovery for GFM setext assessments.

use super::{Lines, block_kind};
use comrak::nodes::{AstNode, NodeValue};
use std::collections::BinaryHeap;

struct Boundaries {
    starts: Vec<bool>,
    ends: Vec<bool>,
    quote_depth: Vec<usize>,
    list_indent: Vec<usize>,
}

pub(super) struct SetextStarts {
    starts: Vec<Option<usize>>,
    list_indent: Vec<usize>,
}

fn indent(line: &str) -> (usize, &str) {
    let mut column = 0;
    let mut bytes = 0;
    for byte in line.bytes() {
        match byte {
            b' ' => column += 1,
            b'\t' => column += 4 - column % 4,
            _ => break,
        }
        bytes += 1;
    }
    (column, line.get(bytes..).unwrap_or_default())
}

fn hyphen_run(line: &str, list_indent: usize) -> usize {
    let (mut width, mut text) = indent(line);
    while width <= 3 {
        let Some(after) = text.strip_prefix('>') else {
            break;
        };
        let after = after.strip_prefix(' ').unwrap_or(after);
        (width, text) = indent(after);
    }
    if width.saturating_sub(list_indent) > 3 {
        return 0;
    }
    let text = text.trim_end();
    if text.bytes().all(|byte| byte == b'-') {
        text.len()
    } else {
        0
    }
}

fn boundaries<'a>(trees: &[&'a AstNode<'a>], lines: &Lines<'_>) -> Boundaries {
    let count = lines.starts.len() + 1;
    let mut starts = vec![false; count];
    let mut ends = vec![false; count];
    let mut quote_delta = vec![0isize; count + 1];
    let mut item_starts = vec![Vec::new(); count];
    for node in trees.iter().flat_map(|tree| tree.descendants()) {
        let data = node.data.borrow();
        let start = data.sourcepos.start.line;
        let end = data.sourcepos.end.line;
        if let NodeValue::Item(item) = &data.value {
            let content = data.sourcepos.start.column.saturating_sub(1) + item.padding;
            if let Some(starts) = item_starts.get_mut(start) {
                starts.push((content, end));
            }
        }
        if matches!(data.value, NodeValue::BlockQuote) {
            if let Some(slot) = quote_delta.get_mut(start) {
                *slot += 1;
            }
            if let Some(slot) = quote_delta.get_mut(end + 1) {
                *slot -= 1;
            }
        }
        if matches!(
            data.value,
            NodeValue::Item(_)
                | NodeValue::BlockQuote
                | NodeValue::ThematicBreak(_)
                | NodeValue::FootnoteDefinition(_)
        ) && let Some(slot) = starts.get_mut(start)
        {
            *slot = true;
        }
        if (block_kind(&data.value, lines.math_fence).is_some()
            || matches!(
                data.value,
                NodeValue::Item(_) | NodeValue::FootnoteDefinition(_)
            ))
            && let Some(slot) = ends.get_mut(end)
        {
            *slot = true;
        }
    }
    let mut depth = 0isize;
    let quote_depth = quote_delta
        .into_iter()
        .map(|delta| {
            depth += delta;
            usize::try_from(depth).unwrap_or_default()
        })
        .collect();
    let mut active_items = BinaryHeap::new();
    let list_indent = item_starts
        .into_iter()
        .enumerate()
        .map(|(line, starts)| {
            for item in starts {
                active_items.push(item);
            }
            while active_items.peek().is_some_and(|(_, end)| *end < line) {
                active_items.pop();
            }
            active_items.peek().map_or(0, |(content, _)| *content)
        })
        .collect();
    Boundaries {
        starts,
        ends,
        quote_depth,
        list_indent,
    }
}

/// Micromark starts a setext token at a reference definition immediately before
/// its heading text. Comrak starts the heading at the first text line instead.
pub(super) fn setext_starts<'a>(
    trees: &[&'a AstNode<'a>],
    lines: &Lines<'_>,
    definitions: &[(usize, usize, String)],
) -> SetextStarts {
    if definitions.is_empty() {
        return SetextStarts {
            starts: Vec::new(),
            list_indent: Vec::new(),
        };
    }
    let boundary = boundaries(trees, lines);
    let mut starts = Vec::with_capacity(lines.starts.len());
    let mut definitions = definitions.iter().peekable();
    let mut first = None;
    let mut first_depth = None;
    for (index, &offset) in lines.starts.iter().enumerate() {
        let line = index + 1;
        let end = lines
            .starts
            .get(index + 1)
            .copied()
            .unwrap_or(lines.text.len());
        let line_text = lines.text.get(offset..end).unwrap_or_default();
        let container_blank = line_text.chars().all(|ch| ch == '>' || ch.is_whitespace());
        let run = hyphen_run(
            line_text,
            boundary.list_indent.get(line).copied().unwrap_or_default(),
        );
        let thematic_opener = run >= 3;
        let short_hyphen = (1..=2).contains(&run);
        let depth = boundary.quote_depth.get(line).copied().unwrap_or_default();
        if boundary.ends.get(index).copied().unwrap_or_default()
            || boundary.starts.get(line).copied().unwrap_or_default()
            || thematic_opener
            || short_hyphen
            || container_blank
            || first_depth.is_some_and(|previous| previous != depth)
        {
            first = None;
            first_depth = None;
        }
        while definitions.peek().is_some_and(|(at, _, _)| *at < line) {
            definitions.next();
        }
        if let Some((at, _, _)) = definitions.peek()
            && *at == line
        {
            first.get_or_insert(*at);
            first_depth.get_or_insert(depth);
        }
        starts.push(first);
    }
    SetextStarts {
        starts,
        list_indent: boundary.list_indent,
    }
}

fn setext_text_start(lines: &Lines<'_>, start: usize, end: usize, list_indent: &[usize]) -> usize {
    (start..end)
        .find(|&line| {
            let begin = lines
                .starts
                .get(line.saturating_sub(1))
                .copied()
                .unwrap_or(0);
            let finish = lines.starts.get(line).copied().unwrap_or(lines.text.len());
            let source = lines.text.get(begin..finish).unwrap_or_default();
            hyphen_run(source, list_indent.get(line).copied().unwrap_or_default()) < 3
        })
        .unwrap_or(start)
}

pub(super) fn assessed_line(
    kind: &str,
    start: usize,
    end: usize,
    lines: &Lines<'_>,
    setext_starts: &SetextStarts,
) -> usize {
    if kind != "setextHeading" {
        return start;
    }
    let text_start = setext_text_start(lines, start, end, &setext_starts.list_indent);
    setext_starts
        .starts
        .get(text_start.saturating_sub(1))
        .and_then(|line| *line)
        .unwrap_or(text_start)
}
