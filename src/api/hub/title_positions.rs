//! Restore physical inline positions after Comrak folds a link title's line breaks.

use comrak::nodes::{AstNode, LineColumn, NodeValue, Sourcepos};

#[derive(Clone, Copy)]
struct Join {
    line: usize,
    column: usize,
    bias_after: usize,
}

struct Positions<'a> {
    source: &'a str,
    starts: &'a [usize],
    /// The offsets of `](`.
    destinations: &'a [usize],
    prefix: usize,
    joins: Vec<Join>,
}

impl Positions<'_> {
    fn before(&self, line: usize) -> usize {
        self.joins.partition_point(|join| join.line < line)
    }

    /// Cover the folded title lines and the enclosing block prefix when
    /// anchoring the next parsed inline on its raw Markdown opener.
    fn radius(&self, pos: LineColumn) -> usize {
        let before = self.before(pos.line);
        let through = self.joins.partition_point(|join| {
            join.line < pos.line || (join.line == pos.line && join.column <= pos.column)
        });
        self.prefix
            .saturating_add(through.saturating_sub(before).saturating_mul(2))
            .saturating_add(2)
    }

    fn offset(&self, pos: LineColumn) -> Option<usize> {
        let before = self.before(pos.line);
        let through = self.joins.partition_point(|join| {
            join.line < pos.line || (join.line == pos.line && join.column <= pos.column)
        });
        let base = *self
            .starts
            .get(pos.line.checked_sub(1)?.checked_add(before)?)?;
        let bias = before
            .checked_sub(1)
            .and_then(|at| self.joins.get(at))
            .map_or(0, |join| join.bias_after);
        let same_indent = through
            .checked_sub(1)
            .filter(|&at| at >= before)
            .and_then(|at| self.joins.get(at))
            .map_or(0, |join| join.bias_after - bias);
        let column = pos.column.checked_sub(1)?.checked_sub(bias)?;
        base.checked_add(column)?
            .checked_add(through - before)?
            .checked_add(same_indent)
    }

    fn physical(&self, at: usize) -> Option<LineColumn> {
        let line = self.starts.partition_point(|&start| start <= at);
        Some(LineColumn {
            line,
            column: at.checked_sub(*self.starts.get(line.checked_sub(1)?)?)? + 1,
        })
    }

    fn add_title(&mut self, line: usize, newlines: &[usize]) {
        let before = self.before(line);
        let Some(&base) = self.starts.get(line.saturating_sub(1) + before) else {
            return;
        };
        let bias = before
            .checked_sub(1)
            .and_then(|at| self.joins.get(at))
            .map_or(0, |join| join.bias_after);
        for (index, &at) in newlines.iter().enumerate() {
            let same = self.joins.len() - before;
            let last_bias = self.joins.last().map_or(0, |join| join.bias_after);
            let same_indent = last_bias - bias;
            let Some(column) = at
                .checked_sub(base)
                .and_then(|n| n.checked_sub(same))
                .and_then(|n| n.checked_sub(same_indent))
            else {
                continue;
            };
            let indent = if index == 0 {
                continuation_indent(self.source.as_bytes(), at + 1).saturating_sub(self.prefix)
            } else {
                0
            };
            self.joins.push(Join {
                line,
                column: column + bias + 1,
                bias_after: last_bias + indent,
            });
        }
    }
}

fn continuation_indent(source: &[u8], mut at: usize) -> usize {
    let start = at;
    loop {
        match source.get(at) {
            Some(b' ' | b'\t') => at += 1,
            Some(b'>') => {
                at += 1;
                if source.get(at) == Some(&b' ') {
                    at += 1;
                }
            }
            _ => break,
        }
    }
    at - start
}

/// The physical line feeds that a parsed inline link's title consumes.
fn title_space(source: &[u8], mut at: usize, newlines: &mut Vec<usize>) -> usize {
    let mut line_start = false;
    loop {
        match source.get(at) {
            Some(b' ' | b'\t') => at += 1,
            Some(b'\n') => {
                newlines.push(at);
                at += 1;
                line_start = true;
            }
            Some(b'>') if line_start => {
                at += 1;
                if source.get(at) == Some(&b' ') {
                    at += 1;
                }
            }
            _ => break,
        }
    }
    at
}

fn title_newlines(source: &[u8], end: usize) -> Vec<usize> {
    if source.get(end) == Some(&b')') {
        return Vec::new();
    }
    let mut newlines = Vec::new();
    let mut at = title_space(source, end.saturating_add(1), &mut newlines);
    let close = match source.get(at) {
        Some(b'"') => b'"',
        Some(b'\'') => b'\'',
        Some(b'(') => b')',
        _ => return Vec::new(),
    };
    at += 1;
    while let Some(&byte) = source.get(at) {
        if byte == b'\\' {
            if source.get(at + 1) == Some(&b'\n') {
                newlines.push(at + 1);
            }
            at += 2;
            continue;
        }
        if byte == close {
            break;
        }
        if byte == b'\n' {
            newlines.push(at);
        }
        at += 1;
    }
    if source.get(at) != Some(&close) {
        return Vec::new();
    }
    at += 1;
    at = title_space(source, at, &mut newlines);
    if source.get(at) == Some(&b')') {
        newlines
    } else {
        Vec::new()
    }
}

fn opener_delta(value: &NodeValue, bytes: &[u8], at: usize, radius: usize) -> isize {
    let is_opener = |offset: isize| {
        at.checked_add_signed(offset)
            .and_then(|at| bytes.get(at))
            .is_some_and(|&byte| match value {
                NodeValue::Link(_) => matches!(byte, b'[' | b'<'),
                NodeValue::Image(_) => byte == b'!',
                _ => false,
            })
    };
    (0..=radius)
        .filter_map(|distance| isize::try_from(distance).ok())
        .flat_map(|distance| [-distance, distance])
        .find(|&delta| is_opener(delta))
        .unwrap_or(0)
}

fn literal_delta(
    node: &AstNode<'_>,
    pos: Sourcepos,
    bytes: &[u8],
    at: usize,
    radius: usize,
) -> Option<isize> {
    let child = node.first_child()?;
    if child.next_sibling().is_some() || pos.start.line != pos.end.line {
        return None;
    }
    let child = child.data.borrow();
    let NodeValue::Text(text) = &child.value else {
        return None;
    };
    if pos.end.column.checked_sub(pos.start.column)? + 1 != text.len() {
        return None;
    }
    (0..=radius)
        .filter_map(|distance| isize::try_from(distance).ok())
        .flat_map(|distance| [-distance, distance])
        .find(|&delta| {
            at.checked_add_signed(delta)
                .and_then(|start| {
                    start
                        .checked_add(text.len())
                        .and_then(|end| bytes.get(start..end))
                })
                .is_some_and(|raw| raw == text.as_bytes())
        })
}

fn collect_title(node: &AstNode<'_>, positions: &mut Positions<'_>) {
    let data = node.data.borrow();
    if !matches!(data.value, NodeValue::Link(_) | NodeValue::Image(_)) {
        return;
    }
    let pos = data.sourcepos;
    let Some(start) = positions.offset(pos.start) else {
        return;
    };
    let Some(end) = positions.offset(pos.end) else {
        return;
    };
    let source = positions.source;
    let delta = opener_delta(
        &data.value,
        source.as_bytes(),
        start,
        positions.radius(pos.start),
    );
    let start = start.checked_add_signed(delta).unwrap_or(start);
    let end = end.checked_add_signed(delta).unwrap_or(end);
    let next = positions.destinations.partition_point(|&at| at < start);
    let inline = positions.destinations.get(next).is_some_and(|&at| at < end);
    if !inline || source.get(start..=end).is_none() {
        return;
    }
    let newlines = title_newlines(source.as_bytes(), end);
    if !newlines.is_empty() {
        positions.add_title(pos.end.line, &newlines);
    }
}

fn remap_inline(node: &AstNode<'_>, positions: &Positions<'_>) {
    let mut data = node.data.borrow_mut();
    let Some(mut start) = positions.offset(data.sourcepos.start) else {
        return;
    };
    let Some(mut end) = positions.offset(data.sourcepos.end) else {
        return;
    };
    // A literal autolink carries only its visible text in its source span.
    // Keep an unrelated nearby bracket from becoming its Markdown opener.
    let bytes = positions.source.as_bytes();
    let radius = positions.radius(data.sourcepos.start);
    let delta = if matches!(data.value, NodeValue::Link(_)) {
        literal_delta(node, data.sourcepos, bytes, start, radius)
            .unwrap_or_else(|| opener_delta(&data.value, bytes, start, radius))
    } else {
        opener_delta(&data.value, bytes, start, radius)
    };
    start = start.checked_add_signed(delta).unwrap_or(start);
    end = end.checked_add_signed(delta).unwrap_or(end);
    if let Some(start) = positions.physical(start) {
        data.sourcepos.start = start;
    }
    if let Some(end) = positions.physical(end) {
        data.sourcepos.end = end;
    }
}

fn restore_block<'a>(
    block: &'a AstNode<'a>,
    source: &str,
    starts: &[usize],
    destinations: &[usize],
) {
    let mut positions = Positions {
        source,
        starts,
        destinations,
        prefix: block.data.borrow().sourcepos.start.column.saturating_sub(1),
        joins: Vec::new(),
    };
    for node in block.descendants().skip(1) {
        collect_title(node, &mut positions);
    }
    if !positions.joins.is_empty() {
        for node in block.descendants().skip(1) {
            remap_inline(node, &positions);
        }
    }
}

/// Comrak counts the line feeds inside a link title as part of one inline line.
/// Its enclosing block keeps physical positions. Map only the inline descendants.
pub(super) fn restore<'a>(root: &'a AstNode<'a>, source: &str) {
    if !source.contains('\n') || !source.contains("](") {
        return;
    }
    let starts = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect::<Vec<_>>();
    let destinations: Vec<_> = source.match_indices("](").map(|(at, _)| at).collect();
    for block in root.descendants().filter(|node| {
        matches!(
            node.data.borrow().value,
            NodeValue::Paragraph | NodeValue::Heading(_)
        )
    }) {
        restore_block(block, source, &starts, &destinations);
    }
}
