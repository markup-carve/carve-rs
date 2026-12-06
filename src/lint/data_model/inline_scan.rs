//! Source masks for brace candidates and cross-line bracket pairs.

use super::{Range, Records};
use std::borrow::Cow;

impl<'a> Records<'a> {
    pub(super) fn attribute_scan_text(&self, index: usize) -> Cow<'a, str> {
        let line = &self.lines[index];
        if !line.text.contains('{') {
            return Cow::Borrowed(line.text);
        }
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
        let mut masks = vec![Vec::new(); self.lines.len()];
        for range in self.ranges {
            let span = match range.kind {
                "autolink" | "code" | "comment" | "critic_comment" | "footnote_ref" | "image"
                | "literal_inline" | "math" | "raw_inline" | "snippet_use" | "symbol" => {
                    Some((range.start, range.end))
                }
                "link" => self.link_tail(range).map(|from| (from, range.end)),
                "inline_extension" => self.formed_brace(range).map(|from| (from, range.end)),
                _ if super::inline_kind(range.kind) && range.kind != "text" => {
                    self.formed_brace(range).map(|from| (from, range.end))
                }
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

    fn formed_brace(&self, range: &Range<'_>) -> Option<usize> {
        let text = self.source.get(range.start..range.end)?;
        text.match_indices('{').find_map(|(at, _)| {
            crate::attr::parse_glued(text, at)
                .filter(|(_, end)| *end == text.len())
                .map(|_| range.start + at)
        })
    }

    fn link_tail(&self, range: &Range<'_>) -> Option<usize> {
        let bytes = self.source.get(range.start..range.end)?.as_bytes();
        let mut depth = 0usize;
        let mut at = 0;
        while at + 1 < bytes.len() {
            match bytes[at] {
                b'\\' => at += 1,
                b'[' => depth += 1,
                b']' if depth > 0 => {
                    depth -= 1;
                    if depth == 0 && bytes[at + 1] == b'(' {
                        return Some(range.start + at + 2);
                    }
                }
                _ => {}
            }
            at += 1;
        }
        None
    }
}
