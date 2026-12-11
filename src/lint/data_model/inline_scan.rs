//! Source masks for brace candidates and cross-line bracket pairs.

use super::{Range, Records};
use std::borrow::Cow;

impl<'a> Records<'a> {
    /// Bracket pairing also skips parsed attribute values (C2-W-107). This is separate from
    /// `attribute_scan_text`, whose data field masks only destinations and snippet uses.
    pub(super) fn bracket_value_masks(&self) -> Vec<Vec<(usize, usize)>> {
        let mut masks = vec![Vec::new(); self.lines.len()];
        // Attribute-scoped rules may be disabled while the bracket lint remains active.
        let fallback = if self.attributes.parts.is_empty() {
            self.formed_attribute_spans()
        } else {
            Vec::new()
        };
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

    fn formed_attribute_spans(&self) -> Vec<(usize, usize)> {
        self.ranges
            .iter()
            .filter(|range| range.has_attrs)
            .filter_map(|range| {
                let text = self.source.get(range.start..range.end)?;
                text.match_indices('{').find_map(|(at, _)| {
                    crate::attr::parse_glued(text, at)
                        .filter(|(_, end)| *end == text.len())
                        .map(|_| (range.start + at, range.end))
                })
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
