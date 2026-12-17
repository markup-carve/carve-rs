//! Lint evidence shared across inline siblings in a paragraph.
use super::{InlineRec, Records, Val};
use crate::lint::data_attrs::{block_extent, forget_value_runs};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

type Masks = HashMap<u32, Vec<usize>>;

struct Slot {
    run: u32,
    at: usize,
    bare: bool,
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
                    self.slots.push(Slot { run, at, bare: false, glued: false });
                    self.slots.push(Slot { run, at: at + 1, bare: false, glued: false });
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
                    let slot = slot_end(text, at);
                    let Some(end) = slot.or_else(|| block_extent(text, at, text.len())) else {
                        at += 1;
                        continue;
                    };
                    let glued = last == Some(at);
                    if let Some(prev) = self.slots.last_mut().filter(|_| glued) {
                        prev.glued = true;
                    }
                    let bare = inline.leaf == "paragraph" && slot.is_some();
                    self.slots.push(Slot { run, at, bare, glued });
                    last = Some(end);
                    at = end;
                }
                _ => at += 1,
            }
        }
    }

    fn finish(self, masks: &mut Masks) {
        if self.slots.iter().filter(|s| s.bare).nth(1).is_some() {
            for slot in self.slots.into_iter().filter(|s| s.bare && !s.glued) {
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
        runs.sort_unstable_by_key(|run| run.start);
        for run in runs {
            let owner = self.holder_chain(run.range).find(|&at| self.kind(at) == run.leaf);
            groups.entry(owner.unwrap_or(run.range)).or_default().scan(&run, &mut masks);
        }
        for group in groups.into_values() {
            group.finish(&mut masks);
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
                "text" => matches!(self.node_key(&self.tree_node(at), "value"), Val::Str(text) if visible_slash(&text)),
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

fn visible_slash(text: &str) -> bool {
    text.match_indices('/').any(|(at, _)| {
        !text[..at].ends_with('{') && !text[at + 1..].starts_with('}')
    })
}
