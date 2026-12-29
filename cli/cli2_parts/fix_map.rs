//! Where an offset of a source stands after the edits of a fix pass.
use std::ops::Range;

/// A replaced range and the byte length of its new text.
pub(super) type Span = (usize, usize, usize);

/// The edits of one pass, none of which meets another.
pub(super) struct EditMap {
    spans: Vec<Span>,
    /// The offset an edit ends at, before and after.
    ends: Vec<(usize, usize)>,
}

impl EditMap {
    pub(super) fn new(mut spans: Vec<Span>) -> Self {
        spans.sort_by_key(|(start, end, _)| (*start, *end));
        let (mut at, mut moved) = (0, 0);
        let mut ends = Vec::with_capacity(spans.len());
        for (start, end, length) in &spans {
            moved += start.saturating_sub(at) + length;
            at = *end;
            ends.push((at, moved));
        }
        Self { spans, ends }
    }

    fn shifted(&self, edits: usize, offset: usize) -> usize {
        let (end, moved) = edits
            .checked_sub(1)
            .and_then(|last| self.ends.get(last))
            .copied()
            .unwrap_or_default();
        let ahead = offset.saturating_sub(end);
        // Within a replaced text, a shorter new text ends before the offset.
        let limit = self
            .spans
            .get(edits)
            .filter(|(start, _, _)| *start < offset)
            .map_or(ahead, |(start, _, length)| {
                start.saturating_sub(end) + length
            });
        moved + ahead.min(limit)
    }

    /// The offset before anything inserted at it.
    pub(super) fn before(&self, offset: usize) -> usize {
        let edits = self
            .spans
            .partition_point(|(start, end, _)| *start < offset && *end <= offset);
        self.shifted(edits, offset)
    }

    /// The offset after anything inserted at it.
    pub(super) fn after(&self, offset: usize) -> usize {
        let edits = self.spans.partition_point(|(_, end, _)| *end <= offset);
        self.shifted(edits, offset)
    }

    /// The offset lies within a replaced text, so it has no place of its own afterwards.
    pub(super) fn replaces(&self, offset: usize) -> bool {
        let edits = self.spans.partition_point(|(start, _, _)| *start < offset);
        edits
            .checked_sub(1)
            .and_then(|last| self.spans.get(last))
            .is_some_and(|(_, end, _)| *end > offset)
    }

    /// The region afterwards, or `None` where an edit replaced text around one of its ends.
    pub(super) fn region(&self, region: &Range<usize>) -> Option<Range<usize>> {
        (!self.replaces(region.start) && !self.replaces(region.end))
            .then(|| self.before(region.start)..self.before(region.end))
    }
}

/// The parts of a replacement around the text that it keeps between its delimiters.
pub(super) fn spans_of(start: usize, old: &str, new: &str) -> Vec<Span> {
    let end = start + old.len();
    let content = old
        .len()
        .checked_sub(1)
        .and_then(|last| old.get(1..last))
        .filter(|content| !content.is_empty());
    if let Some(content) = content
        && let Some(margin) = new.len().checked_sub(content.len())
        && new.get(margin / 2..margin / 2 + content.len()) == Some(content)
    {
        return vec![
            (start, start + 1, margin / 2),
            (end - 1, end, margin - margin / 2),
        ];
    }
    vec![(start, end, new.len())]
}

/// The parts of a moved fence option around the fence line that it keeps: what stands before that line, and the option.
pub(super) fn fence_spans(start: usize, old: &str, new: &str) -> Vec<Span> {
    let fence = old.find("```").unwrap_or(0);
    let kept = [0, fence].into_iter().find_map(|from| {
        let tail = old.get(from..)?;
        let ends = tail.char_indices().map(|(at, own)| at + own.len_utf8());
        let length = ends.rev().find(|end| new.ends_with(&tail[..*end]))?;
        Some((from, length))
    });
    let Some((from, length)) = kept else {
        return vec![(start, start + old.len(), new.len())];
    };
    vec![
        (start, start + from, new.len() - length),
        (start + from + length, start + old.len(), 0),
    ]
}

/// The parts of a rewritten block around the text of each line that it keeps, from its last line up to the first one
/// with no common end.
pub(super) fn line_spans(start: usize, old: &str, new: &str) -> Vec<Span> {
    let (mut old_end, mut new_end) = (old.len(), new.len());
    let mut spans = Vec::new();
    loop {
        let old_line = old[..old_end].rfind('\n').map_or(0, |at| at + 1);
        let new_line = new[..new_end].rfind('\n').map_or(0, |at| at + 1);
        let (own, other) = (&old[old_line..old_end], &new[new_line..new_end]);
        let same = own.bytes().rev().zip(other.bytes().rev());
        let same = same.take_while(|(own, other)| own == other).count();
        let blank = own.is_empty() && other.is_empty();
        if old_line == 0 || new_line == 0 || (same == 0 && !blank) {
            break;
        }
        spans.push((start + old_line, start + old_end - same, other.len() - same));
        (old_end, new_end) = (old_line - 1, new_line - 1);
    }
    spans.push((start, start + old_end, new_end));
    spans
}
