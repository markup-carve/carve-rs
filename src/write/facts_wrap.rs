//! Source coordinates of the physical pieces of a joined table cell.
use super::{NodeKind, V, children, kind, span, text, unescaped_len};

/// C2-L-020, C2-L-021: where each fragment of a cell behind its first starts among `kids`, the
/// inline children of the cell's paragraph. `pieces` are the source ranges of the fragments that
/// are not empty, in the order the reader joins them with one space each (C2-B-184), so the
/// content is read in those coordinates and a node other than text is placed by its position.
/// Gives, for each piece behind the first, the index of the text child that holds the joining
/// space and the byte offset behind it, or `None` where no text child among `kids` holds it.
pub(crate) fn locate_wraps(
    src: &str,
    pieces: &[(usize, usize)],
    kids: &[V<'_>],
) -> Vec<Option<(usize, usize)>> {
    if pieces.len() < 2 {
        return Vec::new();
    }
    let (content, starts) = wrap_content(src, pieces);
    let ranges = child_ranges(&content, &starts, pieces, kids);
    let mut child = 0;
    starts
        .iter()
        .skip(1)
        .map(|&c| {
            let space = c - 1;
            while ranges
                .get(child)
                .is_some_and(|r| r.is_none_or(|(_, b)| b <= space))
            {
                child += 1;
            }
            let (a, b) = ranges.get(child).copied().flatten()?;
            let kid = *kids.get(child)?;
            if kind(kid) != NodeKind::Text || !(a <= space && space < b) {
                return None;
            }
            let offset = unescaped_len(content.get(a..space)?) + 1;
            (text(kid).as_bytes().get(offset - 1) == Some(&b' ')).then_some((child, offset))
        })
        .collect()
}

pub(crate) fn wrap_content(src: &str, pieces: &[(usize, usize)]) -> (String, Vec<usize>) {
    let mut content = String::new();
    let mut starts = Vec::with_capacity(pieces.len());
    for (k, &(a, b)) in pieces.iter().enumerate() {
        if k > 0 {
            content.push(' ');
        }
        starts.push(content.len());
        content.push_str(src.get(a..b).unwrap_or(""));
    }
    (content, starts)
}

pub(crate) fn child_ranges(
    content: &str,
    starts: &[usize],
    pieces: &[(usize, usize)],
    kids: &[V<'_>],
) -> Vec<Option<(usize, usize)>> {
    // Children come in content order, so the piece of each position is found moving forward.
    let mut cursor = 0;
    let mut to_content = |at: usize, end: bool| {
        while let Some(&(a, b)) = pieces.get(cursor) {
            let inside = if end {
                a < at && at <= b
            } else {
                a <= at && at < b
            };
            if inside {
                return starts.get(cursor).map(|&c| c + at - a);
            }
            cursor += 1;
        }
        None
    };
    // The content range of each child: a node other than text by its position, a text child
    // the gap between its neighbors. A node without a position leaves the rest unknown.
    let mut ranges: Vec<Option<(usize, usize)>> = Vec::with_capacity(kids.len());
    let mut from = Some(0);
    let mut open_text = None;
    for (i, &kid) in kids.iter().enumerate() {
        if kind(kid) == NodeKind::Text {
            ranges.push(None);
            open_text = Some(i);
            continue;
        }
        let range = span(kid).and_then(|(a, b)| {
            let start = to_content(a, false)?;
            Some((start, to_content(b, true)?))
        });
        if let (Some(t), Some(f), Some((start, _))) = (open_text.take(), from, range)
            && let Some(r) = ranges.get_mut(t)
        {
            *r = Some((f, start));
        }
        from = range.map(|r| r.1);
        ranges.push(range);
    }
    if let (Some(t), Some(f)) = (open_text, from)
        && let Some(r) = ranges.get_mut(t)
    {
        *r = Some((f, content.len()));
    }
    ranges
}

pub(crate) struct JoinedTextRange {
    pub(crate) index: usize,
    pub(crate) bytes: std::ops::Range<usize>,
}

/// C2-W-140: retain only authored bytes from each fragment. The joining
/// space has no source range and cannot join two independent pair scans.
pub(crate) fn joined_text_ranges(
    source: &str,
    pieces: &[(usize, usize)],
    paragraph: V<'_>,
) -> Vec<JoinedTextRange> {
    let kids: Vec<_> = children(paragraph).iter().collect();
    let (content, starts) = wrap_content(source, pieces);
    let ranges = child_ranges(&content, &starts, pieces, &kids);
    let mut out = Vec::new();
    for (index, (node, range)) in kids.into_iter().zip(ranges).enumerate() {
        let Some((from, to)) = range else { continue };
        if kind(node) != NodeKind::Text || span(node).is_some() {
            continue;
        }
        let first = starts
            .partition_point(|&start| start <= from)
            .saturating_sub(1);
        for (&offset, &(a, b)) in starts.iter().zip(pieces).skip(first) {
            if offset >= to {
                break;
            }
            let start = a + from.saturating_sub(offset);
            let end = b.min(a + (to - offset));
            if start < end {
                out.push(JoinedTextRange {
                    index,
                    bytes: start..end,
                });
            }
        }
    }
    out
}
