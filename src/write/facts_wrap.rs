//! Source coordinates of the physical pieces of a joined table cell.
use super::{NodeKind, V, children, kind, span, text, unescaped_len};
use std::collections::HashMap;

/// C2-L-020, C2-L-021: where each fragment of a cell behind its first starts among `kids`, the
/// inline children of the cell's paragraph. `pieces` are the source ranges of the fragments that
/// are not empty, in the order the reader joins them (C2-B-184), so the content is read in those
/// coordinates and a node other than text is placed by its position. Gives, for each piece behind
/// the first, the index of the text child that holds the joining space and the byte offset behind
/// it, the index of the child behind a hard break and 0, or `None` where `kids` holds neither.
pub(crate) fn locate_wraps(
    src: &str,
    pieces: &[(usize, usize)],
    kids: &[V<'_>],
) -> Vec<Option<(usize, usize)>> {
    if pieces.len() < 2 {
        return Vec::new();
    }
    let breaks = HardBreaks::of(kids);
    let (content, starts) = wrap_content(src, pieces, kids);
    let ranges = child_ranges(&content, &starts, pieces, kids);
    let mut child = 0;
    let mut measured: Option<(usize, usize)> = None;
    pieces
        .iter()
        .zip(starts.iter().skip(1))
        .map(|(&before, &c)| {
            if let Some(at) = breaks.at_end(before) {
                return kids.get(at + 1).map(|_| (at + 1, 0));
            }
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
            // No escape crosses a joining space, so the length goes on from the last one of the same child.
            let (from, len) = measured.filter(|&(from, _)| from >= a).unwrap_or((a, 0));
            let len = len + unescaped_len(content.get(from..space)?);
            measured = Some((space, len));
            let offset = len + 1;
            (text(kid).as_bytes().get(offset - 1) == Some(&b' ')).then_some((child, offset))
        })
        .collect()
}

/// The hard breaks among the children of a cell: the index of each by the source offset of its backslash.
struct HardBreaks(HashMap<usize, usize>);

impl HardBreaks {
    fn of(kids: &[V<'_>]) -> Self {
        let breaks = kids
            .iter()
            .enumerate()
            .filter(|(_, kid)| kind(**kid) == NodeKind::HardBreak);
        Self(
            breaks
                .filter_map(|(at, kid)| Some((span(*kid)?.0, at)))
                .collect(),
        )
    }

    /// The hard break that ends `piece`, behind which no space joins the next one (C2-B-184).
    fn at_end(&self, (_, end): (usize, usize)) -> Option<usize> {
        self.0.get(&end.checked_sub(1)?).copied()
    }
}

/// The joined content of a cell and where each piece starts in it. `kids` are the inline children read from it.
pub(crate) fn wrap_content(
    src: &str,
    pieces: &[(usize, usize)],
    kids: &[V<'_>],
) -> (String, Vec<usize>) {
    let breaks = HardBreaks::of(kids);
    let mut content = String::new();
    let mut starts = Vec::with_capacity(pieces.len());
    let mut before = None;
    for &(a, b) in pieces {
        if before.is_some_and(|piece| breaks.at_end(piece).is_none()) {
            content.push(' ');
        }
        before = Some((a, b));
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
    let (content, starts) = wrap_content(source, pieces, &kids);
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
