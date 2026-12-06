//! Source masks for brace candidates and cross-line bracket pairs.

use super::{Range, Records};
use std::borrow::Cow;
use std::collections::HashMap;

impl<'a> Records<'a> {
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

    /// The first `{` of the range whose glued block run (`attr::parse_glued`) ends the range.
    fn formed_brace(&self, range: &Range<'_>) -> Option<usize> {
        let text = self.source.get(range.start..range.end)?;
        let mut runs = GluedRuns::new(self.source, range.end);
        text.match_indices('{')
            .map(|(at, _)| range.start + at)
            .find(|&at| runs.end_from(at) == Some(range.end))
    }

    fn link_tail(&self, range: &Range<'_>) -> Option<usize> {
        let text = self.source.get(range.start..range.end)?;
        for (at, _) in text.match_indices("](") {
            let Some(end) = crate::inline::direct_link_tail_end(text, at + 1) else {
                continue;
            };
            if end == text.len()
                || crate::attr::parse_glued(text, end).is_some_and(|(_, last)| last == text.len())
            {
                return Some(range.start + at + 2);
            }
        }
        self.formed_brace(range)
    }
}

/// The ends of glued block runs in one range, each block read once, so a line of glued openers
/// stays linear (carve#6488): the blocks of `{a=x{a=x…` share one value, read once.
struct GluedRuns<'s> {
    source: &'s str,
    end: usize,
    /// Where the run of non-empty blocks from a position ends.
    tails: HashMap<usize, usize>,
    /// First delimiter after the last opener checked; opener positions increase.
    special: Option<(usize, u8)>,
}

impl<'s> GluedRuns<'s> {
    fn new(source: &'s str, end: usize) -> Self {
        Self {
            source,
            end,
            tails: HashMap::new(),
            special: None,
        }
    }

    /// The end of the run at `at`, as `attr::parse_glued` reads it: an empty first block is the
    /// whole run, and an empty later block ends it.
    fn end_from(&mut self, at: usize) -> Option<usize> {
        if self.unquoted_pipe(at) {
            return None;
        }
        match self.block(at)? {
            (stop, true) => Some(stop),
            (stop, false) => Some(self.tail(stop)),
        }
    }

    /// A pipe before a closer, quote, escape or line break refuses every opener before it.
    fn unquoted_pipe(&mut self, at: usize) -> bool {
        let bytes = self.source.as_bytes();
        let next = match self.special {
            Some((pos, byte)) if at < pos => (pos, byte),
            _ => {
                let next = (at + 1..self.end)
                    .find_map(|i| match bytes.get(i).copied()? {
                        byte @ (b'|' | b'}' | b'"' | b'\'' | b'\\' | b'\n') => Some((i, byte)),
                        _ => None,
                    })
                    .unwrap_or((self.end, 0));
                self.special = Some(next);
                next
            }
        };
        next.1 == b'|'
    }

    fn tail(&mut self, from: usize) -> usize {
        let mut path = Vec::new();
        let mut at = from;
        let stop = loop {
            if let Some(&known) = self.tails.get(&at) {
                break known;
            }
            match self.block(at) {
                Some((next, false)) => {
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

#[cfg(test)]
mod tests {
    use super::GluedRuns;

    #[test]
    fn cached_pipe_barrier_keeps_glued_run_ends() {
        let alphabet = b"{a=x |}\\\"'q";
        let mut seed = 0x5507_u64;
        for case in 0..1_000 {
            let mut source = String::new();
            for _ in 0..(case % 73) {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                source.push(char::from(alphabet[(seed as usize) % alphabet.len()]));
            }
            let mut cached = GluedRuns::new(&source, source.len());
            for (at, _) in source.match_indices('{') {
                let mut original = GluedRuns::new(&source, source.len());
                original.special = Some((source.len(), 0));
                assert_eq!(
                    cached.end_from(at),
                    original.end_from(at),
                    "case {case}: {source:?}"
                );
            }
        }
    }
}
