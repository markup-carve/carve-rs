//! The order of a tree: its letters, and between them the attributes, raw formats and targets of nodes and those that
//! texts only spell. Two orders side by side tell what became of each one.

use super::{Construct, Part, Range, spelling_of};
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

/// The lengths of the groups that two texts are matched by: the shorter ones fill the gaps of the longer ones.
const GROUPS: [usize; 5] = [32, 16, 8, 4, 2];

/// The first and the number of the characters that stand for constructs between the letters.
const FIRST_SIGN: u32 = 0xE000;
const SIGNS: u32 = 0x1900;

/// An attribute, raw format or target, whose sign stands at `at`.
#[derive(Debug, Clone, Copy)]
struct Mark {
    at: usize,
    /// The node, or `None` where a text spells the construct.
    owner: Option<usize>,
}

/// A construct since the last letter.
#[derive(Debug, Clone)]
struct Waiting {
    sign: char,
    keys: Vec<String>,
    owner: Option<usize>,
}

/// The letters of a tree with a sign for each construct, and the marks of the constructs by their keys.
#[derive(Debug, Default, Clone)]
pub(super) struct Order {
    letters: Vec<char>,
    marks: HashMap<String, Vec<Mark>>,
    /// The start and the end of each slot beside the children of a node. A write can lose one with its text.
    slots: Vec<Option<Range>>,
    waiting: Vec<Waiting>,
}

/// The sign of a construct: the same for a node and a text, and mostly another one for another construct.
fn sign_of(key: &str) -> char {
    // A target and the source of an image have one sign.
    let name = key.strip_prefix("target ").or(key.strip_prefix("image "));
    let sum = name
        .unwrap_or(key)
        .bytes()
        .fold(0, |sum, byte| (sum * 31 + u32::from(byte)) % SIGNS);
    char::from_u32(FIRST_SIGN + sum).unwrap_or('\u{E000}')
}

fn is_sign(c: char) -> bool {
    (FIRST_SIGN..FIRST_SIGN + SIGNS).contains(&u32::from(c))
}

impl Order {
    pub(super) const fn len(&self) -> usize {
        self.letters.len()
    }

    /// Adds a construct with one sign for its `keys`.
    pub(super) fn mark(&mut self, keys: Vec<String>, owner: Option<usize>) {
        let sign = keys.first().map_or('\u{E000}', |key| sign_of(key));
        self.waiting.push(Waiting { sign, keys, owner });
    }

    pub(super) fn add(&mut self, letters: impl Iterator<Item = char>) {
        let mut letters = letters.peekable();
        if letters.peek().is_some() {
            self.settle();
            self.letters.extend(letters);
        }
    }

    /// Writes the signs since the last letter in one order: the parse joins the attributes of a node and those behind it.
    pub(super) fn settle(&mut self) {
        let mut waiting = std::mem::take(&mut self.waiting);
        waiting.sort_by_key(|construct| construct.sign);
        for Waiting { sign, keys, owner } in waiting {
            let at = self.letters.len();
            for key in keys {
                self.marks.entry(key).or_default().push(Mark { at, owner });
            }
            self.letters.push(sign);
        }
    }

    pub(super) fn add_slot(&mut self) -> usize {
        self.slots.push(None);
        self.slots.len() - 1
    }

    pub(super) fn enter_slot(&mut self, slot: usize) {
        self.settle();
        let at = self.letters.len();
        if let Some(slot) = self.slots.get_mut(slot) {
            slot.get_or_insert((at, at));
        }
    }

    pub(super) fn leave_slot(&mut self, slot: usize) {
        self.settle();
        let at = self.letters.len();
        if let Some(Some((_, end))) = self.slots.get_mut(slot) {
            *end = at;
        }
    }

    /// The letters of `range` without the signs.
    pub(super) fn letters_in(&self, (start, end): Range) -> impl DoubleEndedIterator<Item = char> {
        let part = self.letters.get(start..end.min(self.letters.len()));
        let letters = part.unwrap_or_default().iter().copied();
        letters.filter(|c| !is_sign(*c))
    }

    fn of(&self, key: &str) -> &[Mark] {
        self.marks.get(key).map_or(&[], Vec::as_slice)
    }

    /// The order without each slot that `source` lacks: what a lost title spells is no text of the source.
    fn kept_in(&self, source: &Self) -> Cow<'_, Self> {
        let lost = self.lost_in(source);
        if lost.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut kept = Self::default();
        let mut from = 0;
        for &(start, end) in &lost {
            let part = self.letters.get(from..start).unwrap_or_default();
            kept.letters.extend(part);
            from = end;
        }
        let rest = self.letters.get(from..).unwrap_or_default();
        kept.letters.extend(rest);
        for (key, marks) in &self.marks {
            kept.marks.insert(key.clone(), marks_without(marks, &lost));
        }
        Cow::Owned(kept)
    }

    /// The slots that `source` lacks, in order and apart.
    fn lost_in(&self, source: &Self) -> Vec<Range> {
        if self.slots.is_empty() {
            return Vec::new();
        }
        let slots_of = |order: &Self| -> Vec<(Range, String)> {
            let slots = order.slots.iter().copied().flatten();
            slots
                .map(|slot| (slot, order.letters_in(slot).collect()))
                .collect()
        };
        let kept: HashSet<String> = slots_of(source).into_iter().map(|(_, text)| text).collect();
        let mut slots = slots_of(self);
        slots.sort_by_key(|((start, _), _)| *start);
        let mut lost: Vec<Range> = Vec::new();
        for ((start, end), text) in slots {
            let start = start.max(lost.last().map_or(0, |(_, end)| *end));
            if end > start && !kept.contains(&text) {
                lost.push((start, end));
            }
        }
        lost
    }
}

/// `marks` where the ranges `lost` are taken out of the letters.
fn marks_without(marks: &[Mark], lost: &[Range]) -> Vec<Mark> {
    let mut lost = lost.iter().peekable();
    let mut passed = 0;
    let mut kept = Vec::new();
    for mark in marks {
        while let Some((start, end)) = lost.next_if(|(_, end)| *end <= mark.at) {
            passed += end - start;
        }
        if lost.peek().is_none_or(|(start, _)| mark.at < *start) {
            let at = mark.at - passed;
            kept.push(Mark { at, ..*mark });
        }
    }
    kept
}

/// Part of two texts: `from` up to `to` in the left one, `start` up to `end` in the right one.
#[derive(Debug, Clone, Copy)]
struct Gap {
    from: usize,
    to: usize,
    start: usize,
    end: usize,
}

impl Gap {
    const fn is_open(self) -> bool {
        self.from < self.to && self.start < self.end
    }
}

/// Where each group of `size` letters of the left text of a gap stands.
struct Groups<'t> {
    size: usize,
    from: usize,
    heads: HashMap<&'t [char], usize>,
    /// The next place of the group at each place.
    nexts: Vec<Option<usize>>,
}

impl<'t> Groups<'t> {
    fn of(left: &'t [char], gap: Gap, size: usize) -> Self {
        let part = left.get(gap.from..gap.to).unwrap_or_default();
        let mut groups = Self {
            size,
            from: gap.from,
            heads: HashMap::new(),
            nexts: vec![None; part.len()],
        };
        for (at, group) in part.windows(size).enumerate().rev() {
            let next = groups.heads.insert(group, gap.from + at);
            if let Some(place) = groups.nexts.get_mut(at) {
                *place = next;
            }
        }
        groups
    }

    /// The first place of `group` at or behind `at`. `at` only grows, so each place is passed once.
    fn next(&mut self, group: &[char], at: usize) -> Option<usize> {
        let head = self.heads.get_mut(group)?;
        while *head < at {
            let Some(next) = self.nexts.get(*head - self.from).copied().flatten() else {
                self.heads.remove(group);
                return None;
            };
            *head = next;
        }
        Some(*head)
    }

    /// The first rest of `gap` where both texts go on with one group, with the fewest letters passed, or its end.
    fn nearest(&mut self, right: &[char], gap: Gap) -> Gap {
        let mut best = Gap {
            from: gap.to,
            start: gap.end,
            ..gap
        };
        let mut passed = usize::MAX;
        let part = right.get(gap.start..gap.end).unwrap_or_default();
        for (skipped, group) in part.windows(self.size).enumerate() {
            if skipped >= passed {
                break;
            }
            if let Some(from) = self.next(group, gap.from)
                && from - gap.from + skipped < passed
            {
                passed = from - gap.from + skipped;
                let start = gap.start + skipped;
                best = Gap { from, start, ..gap };
            }
        }
        best
    }
}

/// The letters that two texts share in one order. The cost is linear: each step passes what it looked at.
#[derive(Debug)]
struct SharedLetters {
    /// How many shared letters stand before each letter and before the end.
    left: Vec<usize>,
    right: Vec<usize>,
}

impl SharedLetters {
    fn of(left: &[char], right: &[char]) -> Self {
        let mut shared = Self {
            left: vec![0; left.len() + 1],
            right: vec![0; right.len() + 1],
        };
        let mut gaps = vec![Gap {
            from: 0,
            to: left.len(),
            start: 0,
            end: right.len(),
        }];
        for size in GROUPS {
            let mut rest = Vec::new();
            for gap in gaps {
                shared.match_groups((left, right), gap, size, &mut rest);
            }
            gaps = rest;
        }
        for gap in gaps {
            shared.share_ends((left, right), gap);
        }
        for counts in [&mut shared.left, &mut shared.right] {
            let mut before = 0;
            for count in counts {
                before += std::mem::replace(count, before);
            }
        }
        shared
    }

    fn share(&mut self, at: usize, place: usize) {
        if let (Some(left), Some(right)) = (self.left.get_mut(at), self.right.get_mut(place)) {
            (*left, *right) = (1, 1);
        }
    }

    /// Shares the letters that both texts of `gap` start with, and gives what is left.
    fn share_start(&mut self, (left, right): (&[char], &[char]), mut gap: Gap) -> Gap {
        while gap.is_open() && left.get(gap.from) == right.get(gap.start) {
            self.share(gap.from, gap.start);
            gap.from += 1;
            gap.start += 1;
        }
        gap
    }

    /// Shares single letters last: at the end of a gap, they often belong to a lost node.
    fn share_ends(&mut self, (left, right): (&[char], &[char]), gap: Gap) {
        let mut gap = self.share_start((left, right), gap);
        while gap.is_open() && left.get(gap.to - 1) == right.get(gap.end - 1) {
            gap.to -= 1;
            gap.end -= 1;
            self.share(gap.to, gap.end);
        }
    }

    /// Matches `gap` by groups of `size` letters, and adds the gaps that stay to `rest`.
    fn match_groups(
        &mut self,
        texts: (&[char], &[char]),
        gap: Gap,
        size: usize,
        rest: &mut Vec<Gap>,
    ) {
        let mut left = self.share_start(texts, gap);
        let mut groups = Groups::of(texts.0, left, size);
        while left.is_open() {
            let next = groups.nearest(texts.1, left);
            let before = Gap {
                to: next.from,
                end: next.start,
                ..left
            };
            if before.is_open() {
                rest.push(before);
            }
            left = self.share_start(texts, next);
        }
    }
}

/// `marks` by the number of shared letters before them.
fn by_place(marks: &[Mark], shared: &[usize]) -> HashMap<usize, Vec<Mark>> {
    let mut places: HashMap<usize, Vec<Mark>> = HashMap::new();
    for mark in marks {
        let place = shared.get(mark.at).copied().unwrap_or_default();
        places.entry(place).or_default().push(*mark);
    }
    places
}

/// Takes the first `count` of nodes from `marks`: a node can be lost, a text stays.
fn drop_nodes(marks: &mut Vec<Mark>, mut count: usize) {
    marks.retain(|mark| {
        let stays = mark.owner.is_none() || count == 0;
        count -= usize::from(!stays);
        stays
    });
}

fn text_count(marks: &[Mark]) -> usize {
    marks.iter().filter(|mark| mark.owner.is_none()).count()
}

/// The owners in `found` that stand where `wanted` has a text. Only a lost raw node leaves its format in a text.
fn owners_at_texts(mut wanted: Vec<Mark>, mut found: Vec<Mark>, is_raw: bool) -> Vec<usize> {
    if !is_raw && text_count(&found) >= text_count(&wanted) {
        return Vec::new();
    }
    let extra = found.len().saturating_sub(wanted.len());
    let lost = wanted.len().saturating_sub(found.len());
    drop_nodes(&mut wanted, lost);
    found.reverse();
    drop_nodes(&mut found, extra);
    let pairs = wanted.iter().zip(found.iter().rev());
    pairs
        .filter(|(text, _)| text.owner.is_none())
        .filter_map(|(_, mark)| mark.owner)
        .collect()
}

/// The orders of a tree and of its source side by side.
pub(super) struct OrderPair<'t> {
    tree: Cow<'t, Order>,
    source: &'t Order,
    shared: OnceCell<SharedLetters>,
    /// The nodes of each key that stand in the place of a text.
    known: RefCell<HashMap<String, HashSet<usize>>>,
}

impl<'t> OrderPair<'t> {
    pub(super) fn of(tree: &'t Order, source: &'t Order) -> Self {
        Self {
            tree: tree.kept_in(source),
            source,
            shared: OnceCell::new(),
            known: RefCell::default(),
        }
    }

    /// Whether `construct` of the source stands in the place of a text of the tree.
    pub(super) fn is_at_text(&self, construct: &Construct) -> bool {
        let key = spelling_of(construct);
        if text_count(self.tree.of(key)) == 0 {
            return false;
        }
        let mut known = self.known.borrow_mut();
        let owners = known
            .entry(key.to_string())
            .or_insert_with(|| self.compare(key, construct.part == Part::Raw));
        owners.contains(&construct.place)
    }

    fn compare(&self, key: &str, is_raw: bool) -> HashSet<usize> {
        let (tree, source) = (&self.tree, self.source);
        let shared = self
            .shared
            .get_or_init(|| SharedLetters::of(&tree.letters, &source.letters));
        let mut wanted = by_place(tree.of(key), &shared.left);
        let found = by_place(source.of(key), &shared.right);
        found
            .into_iter()
            .flat_map(|(place, marks)| {
                owners_at_texts(wanted.remove(&place).unwrap_or_default(), marks, is_raw)
            })
            .collect()
    }
}
