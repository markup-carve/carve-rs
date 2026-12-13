//! Source masks for brace candidates and cross-line bracket pairs.

use super::{Range, Records};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

impl<'a> Records<'a> {
    /// Bracket pairing also skips parsed attribute values (C2-W-107). This is separate from
    /// `attribute_scan_text`, whose data field masks only destinations and snippet uses.
    pub(super) fn bracket_value_masks(&self) -> Vec<Vec<(usize, usize)>> {
        let mut masks = vec![Vec::new(); self.lines.len()];
        // A parsed inline range may have no part even when another node has parts.
        let covered: HashSet<usize> = self
            .attributes
            .owners
            .iter()
            .map(|owner| owner.range as usize)
            .collect();
        let fallback = self.formed_attribute_spans(&covered);
        let spans = self
            .attributes
            .parts
            .iter()
            .map(|part| (part.start, part.end))
            .chain(fallback);
        for (start, end) in spans {
            let first = self.lines.partition_point(|line| line.end <= start);
            for (index, line) in self.lines.iter().enumerate().skip(first) {
                if line.start >= end {
                    break;
                }
                let from = start.max(line.start);
                let to = end.min(line.end);
                if from < to {
                    masks[index].push((from - line.start, to - line.start));
                }
            }
        }
        for ranges in &mut masks {
            ranges.sort_unstable();
        }
        masks
    }

    fn formed_attribute_spans(&self, covered: &HashSet<usize>) -> Vec<(usize, usize)> {
        self.ranges
            .iter()
            .enumerate()
            .filter(|(index, range)| range.has_attrs && !covered.contains(index))
            .filter_map(|(_, range)| {
                let text = self.source.get(range.start..range.end)?;
                let mut runs = GluedRuns::new(
                    self.source,
                    range.end,
                    matches!(range.kind, "span" | "inline_extension"),
                );
                text.match_indices('{')
                    .map(|(at, _)| range.start + at)
                    .find(|&at| runs.end_from(at) == Some(range.end))
                    .map(|at| (at, range.end))
            })
            .collect()
    }

    pub(super) fn attribute_scan_text(&self, index: usize) -> Cow<'a, str> {
        let line = &self.lines[index];
        let masks = &self
            .attribute_masks
            .get_or_init(|| self.build_attribute_masks())[index];
        if masks.is_empty() {
            return Cow::Borrowed(line.text);
        }
        if let Some(text) = masked_on_boundaries(line.text, line.start, masks) {
            return Cow::Owned(text);
        }
        let mut bytes = line.text.as_bytes().to_vec();
        for &(from, to) in masks {
            let from = from.saturating_sub(line.start).min(bytes.len());
            let to = to.saturating_sub(line.start).min(bytes.len());
            bytes[from..to].fill(0);
        }
        Cow::Owned(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn build_attribute_masks(&self) -> Vec<Vec<(usize, usize)>> {
        crate::lint::data_attrs::forget_value_runs();
        let mut masks = vec![Vec::new(); self.lines.len()];
        for range in self.ranges {
            let span = match range.kind {
                "autolink" | "code" | "comment" | "critic_comment" | "footnote_ref" | "image"
                | "literal_inline" | "math" | "raw_inline" | "snippet_use" | "symbol" => {
                    Some((range.start, range.end))
                }
                "link" => self.link_tail(range),
                _ => None,
            };
            let Some((from, to)) = span.filter(|(from, to)| from < to) else {
                continue;
            };
            let first = self.lines.partition_point(|line| line.end <= from);
            for line in self.lines.iter().enumerate().skip(first) {
                let (index, line) = line;
                if line.start >= to {
                    break;
                }
                let start = from.max(line.start);
                let end = to.min(line.end);
                if start < end {
                    masks[index].push((start, end));
                }
            }
        }
        masks
    }

    fn link_tail(&self, range: &Range<'_>) -> Option<(usize, usize)> {
        let text = self.source.get(range.start..range.end)?;
        for (at, _) in text.match_indices("](") {
            let Some(end) = crate::inline::direct_link_tail_end(text, at + 1) else {
                continue;
            };
            if end == text.len() || crate::attr::parse_glued(text, end).is_some_and(|(_, last)| last == text.len()) {
                return Some((range.start + at + 2, range.start + end));
            }
        }
        None
    }
}

/// The ends of glued block runs in one range, each block read once, so a line of glued openers
/// stays linear (carve#6488): the blocks of `{a=x{a=x…` share one value, read once.
struct GluedRuns<'s> {
    source: &'s str,
    end: usize,
    allow_empty: bool,
    /// Where a parsed glued run from a position ends.
    tails: HashMap<usize, usize>,
}

impl<'s> GluedRuns<'s> {
    fn new(source: &'s str, end: usize, allow_empty: bool) -> Self {
        Self {
            source,
            end,
            allow_empty,
            tails: HashMap::new(),
        }
    }

    /// The end of the run at `at`. Spans and inline extensions also take empty blocks.
    fn end_from(&mut self, at: usize) -> Option<usize> {
        match self.block(at)? {
            (stop, true) if self.allow_empty => Some(self.tail(stop)),
            (stop, true) => Some(stop),
            (stop, false) => Some(self.tail(stop)),
        }
    }

    fn tail(&mut self, from: usize) -> usize {
        let mut path = Vec::new();
        let mut at = from;
        let stop = loop {
            if let Some(&known) = self.tails.get(&at) {
                break known;
            }
            match self.block(at) {
                Some((next, empty)) if !empty || self.allow_empty => {
                    path.push(at);
                    at = next;
                }
                _ => break at,
            }
        };
        for at in path {
            self.tails.insert(at, stop);
        }
        stop
    }

    /// The end of the block at `at` and whether it is empty.
    fn block(&self, at: usize) -> Option<(usize, bool)> {
        let b = self.source.as_bytes();
        if b.get(at) != Some(&b'{') {
            return None;
        }
        let inner = (at + 1..self.end).find(|&i| b.get(i) != Some(&b' '))?;
        if b.get(inner) == Some(&b'}') {
            return Some((inner + 1, true));
        }
        crate::lint::data_attrs::block_extent(self.source, at, self.end).map(|stop| (stop, false))
    }
}

/// The line with each mask filled with NUL bytes, built from slices when every mask edge falls on
/// a character boundary; then no character is split and the lossy reading would change nothing.
/// Masks must start in order, so a mask's part before `at` lies inside an earlier one.
fn masked_on_boundaries(text: &str, base: usize, masks: &[(usize, usize)]) -> Option<String> {
    if !masks.windows(2).all(|pair| pair[0].0 <= pair[1].0) {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for &(from, to) in masks {
        let from = from.saturating_sub(base).min(text.len()).max(at);
        let to = to.saturating_sub(base).min(text.len());
        if from >= to {
            continue;
        }
        if !text.is_char_boundary(from) || !text.is_char_boundary(to) {
            return None;
        }
        out.push_str(&text[at..from]);
        out.extend(std::iter::repeat_n('\0', to - from));
        at = to;
    }
    out.push_str(&text[at..]);
    Some(out)
}
