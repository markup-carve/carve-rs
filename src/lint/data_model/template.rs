//! Lint evidence shared across inline siblings in a paragraph.
use super::{InlineRec, Records, text_at};
use crate::lint::data_attrs::{block_extent, forget_value_runs};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

type Masks = HashMap<u32, Vec<usize>>;

struct Slot {
    run: u32,
    at: usize,
    bare: Option<usize>,
    glued: bool,
}

impl Slot {
    fn hide(self, masks: &mut Masks) {
        masks.entry(self.run).or_default().push(self.at);
    }
}

#[derive(Default)]
struct Group {
    slots: Vec<Slot>,
    opens: Vec<usize>,
}

fn slot_end(text: &str, at: usize) -> Option<usize> {
    let mut bytes = text[at + 1..].bytes();
    let first = bytes.next()?;
    if !first.is_ascii_alphabetic() && first != b'_' {
        return None;
    }
    let end = at + 2 + bytes.take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')).count();
    (text.as_bytes().get(end) == Some(&b'}')).then_some(end + 1)
}

// A fresh unquoted opener starts a new candidate. Avoid rereading a shared malformed suffix.
fn attribute_end(text: &str, at: usize) -> Option<usize> {
    let next = text[at + 1..].bytes().find(|b| matches!(b, b'{' | b'}' | b'"' | 39))?;
    if next == b'{' {
        return None;
    }
    block_extent(text, at, text.len())
}

impl Group {
    fn scan(&mut self, inline: &InlineRec<'_>, masks: &mut Masks) {
        let run = inline.range;
        let text = inline.text;
        let mut last = None;
        let mut at = 0;
        while at < text.len() {
            match &text.as_bytes()[at..] {
                [b'\\', ..] => at += 2,
                [b'{', b'{', ..] => {
                    self.opens.push(self.slots.len());
                    self.slots.push(Slot { run, at, bare: None, glued: false });
                    self.slots.push(Slot { run, at: at + 1, bare: None, glued: false });
                    at += 2;
                }
                [b'}', b'}', ..] => {
                    if let Some(from) = self.opens.pop() {
                        for slot in self.slots.drain(from..) {
                            slot.hide(masks);
                        }
                    }
                    at += 2;
                }
                [b'{', ..] => {
                    last = self.candidate(inline, at, last);
                    at += 1;
                }
                _ => at += 1,
            }
        }
    }

    fn candidate(&mut self, inline: &InlineRec<'_>, at: usize, last: Option<usize>) -> Option<usize> {
        let run = inline.range;
        if last.is_some_and(|end| at < end) {
            self.slots.push(Slot { run, at, bare: None, glued: false });
            return last;
        }
        let slot = slot_end(inline.text, at);
        let end = slot.or_else(|| attribute_end(inline.text, at));
        let glued = last == Some(at) && end.is_some();
        if let Some(prev) = self.slots.last_mut().filter(|_| glued) {
            prev.glued = true;
        }
        let bare = (inline.leaf == "paragraph" && slot.is_some()).then_some(inline.start + at);
        self.slots.push(Slot { run, at, bare, glued });
        end
    }

    fn finish(self, masks: &mut Masks) {
        // Retained and flattened runs can overlap at the same physical opening.
        let mut offsets = self.slots.iter().filter_map(|s| s.bare);
        let Some(first) = offsets.next() else { return };
        if offsets.any(|at| at != first) {
            for slot in self.slots.into_iter().filter(|s| s.bare.is_some() && !s.glued) {
                slot.hide(masks);
            }
        }
    }
}

impl<'a> Records<'a> {
    pub(super) fn template_text(&self, inline: &InlineRec<'a>) -> Cow<'a, str> {
        let masks = self.template_masks.get_or_init(|| self.build_template_masks());
        let Some(offsets) = masks.get(&inline.range) else {
            return Cow::Borrowed(inline.text);
        };
        let mut text = inline.text.to_owned();
        for &at in offsets {
            text.replace_range(at..at + 1, " ");
        }
        Cow::Owned(text)
    }

    fn build_template_masks(&self) -> Masks {
        forget_value_runs();
        let mut groups = HashMap::<_, Group>::new();
        let mut masks = Masks::new();
        let mut runs: Vec<_> = (0..self.ranges.len()).filter_map(|at| self.text_run(at))
            .filter(|run| run.text.contains(['{', '}'])).collect();
        // The range walk can visit siblings in reverse source order.
        // Prefer paragraph evidence for a title repeated in a synthetic
        // fallback paragraph, independent of the order of other runs.
        runs.sort_unstable_by_key(|run| (run.start, run.end, run.leaf != "paragraph"));
        // A claim copies the same source run into its fallback. Count it
        // once in the paragraph and share its resulting mask with the copies.
        let mut copies = Vec::new();
        for group in runs.chunk_by(|a, b| a.start == b.start && a.end == b.end) {
            let Some((run, rest)) = group.split_first() else { continue };
            copies.extend(rest.iter().map(|copy| (copy.range, run.range)));
            let owner = self.holder_chain(run.range).find(|&at| self.kind(at) == run.leaf);
            let Some(span) = self.ranges.get(owner.unwrap_or(run.range) as usize) else { continue };
            groups.entry((span.start, span.end)).or_default().scan(run, &mut masks);
        }
        for group in groups.into_values() {
            group.finish(&mut masks);
        }
        for (copy, original) in copies {
            if let Some(hidden) = masks.get(&original) {
                masks.insert(copy, hidden.clone());
            }
        }
        masks
    }

    pub(super) fn glob_slash(&self, inline: &InlineRec<'_>) -> bool {
        inline.text.contains('/') && self.glob_slashes.get_or_init(|| self.visible_slashes()).contains(&inline.range)
    }

    fn visible_slashes(&self) -> HashSet<u32> {
        let mut result = HashSet::new();
        for (index, range) in self.ranges.iter().enumerate() {
            let at = index as u32;
            let visible = match range.kind {
                "text" => visible_slash(text_at(self.source, range.start, range.end)),
                "emphasis" => self.source.as_bytes().get(range.start) == Some(&b'/'),
                _ => false,
            };
            if visible {
                for owner in self.holder_chain(at) {
                    match self.kind(owner) {
                        "autolink" | "code" | "comment" | "critic_comment" | "footnote_ref" | "image"
                        | "literal_inline" | "math" | "raw_inline" | "snippet_use" | "symbol" => break,
                        "strong" => { result.insert(owner); }
                        _ => {}
                    }
                }
            }
        }
        result
    }
}

fn escaped(before: &str) -> bool {
    before.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

fn visible_slash(text: &str) -> bool {
    text.match_indices('/').any(|(at, _)| {
        let before = &text[..at];
        !escaped(before) && !text[at + 1..].starts_with('}') && before.strip_suffix('{').is_none_or(escaped)
    })
}
