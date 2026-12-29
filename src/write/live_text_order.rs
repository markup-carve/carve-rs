//! The order of a tree: its letters, and between them the attributes, raw formats and targets of nodes and those that
//! texts only spell. Two orders side by side tell what became of each one.

use super::{Construct, Part, spelling_of};
use crate::ast::NodeKind;
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;

const LONGEST_GROUP: usize = 32;

/// The lengths of the groups that two texts are matched by: the shorter ones fill the gaps of the longer ones.
const GROUPS: [usize; 5] = [LONGEST_GROUP, 16, 8, 4, 2];

/// How many letters behind a slot tell it from another one.
const REST: usize = 16;

/// An attribute, raw format or target behind the first `at` letters of a tree.
#[derive(Debug, Clone, Copy)]
struct Mark {
    at: usize,
    /// The number of marks before this one.
    index: usize,
    /// The index and the type of the node, or `None` where a text spells the construct.
    owner: Option<(usize, NodeKind)>,
}

impl Mark {
    fn kind(&self) -> Option<NodeKind> {
        self.owner.map(|(_, kind)| kind)
    }
}

/// The letters of a slot, as of a title, and the marks in it. A write can lose it with its text.
#[derive(Debug, Default, Clone)]
struct Slot {
    letters: Range<usize>,
    marks: Range<usize>,
    is_entered: bool,
    /// Whether the write names a loss at the slot or around it. Only such a slot can be lost.
    is_reported: bool,
}

/// The letters of a tree, and the marks between them by the keys of the constructs.
#[derive(Debug, Default, Clone)]
pub(super) struct Order {
    letters: Vec<char>,
    marks: HashMap<String, Vec<Mark>>,
    mark_count: usize,
    /// The slots beside the children of a node.
    slots: Vec<Slot>,
}

impl Order {
    pub(super) const fn len(&self) -> usize {
        self.letters.len()
    }

    /// Marks a construct of a node, or of a text without an `owner`.
    pub(super) fn mark(&mut self, key: String, owner: Option<(usize, NodeKind)>) {
        let (at, index) = (self.len(), self.mark_count);
        let marks = self.marks.entry(key).or_default();
        marks.push(Mark { at, index, owner });
        self.mark_count += 1;
    }

    pub(super) fn add(&mut self, letters: impl Iterator<Item = char>) {
        self.letters.extend(letters);
    }

    pub(super) fn add_slot(&mut self, is_reported: bool) -> usize {
        self.slots.push(Slot {
            is_reported,
            ..Slot::default()
        });
        self.slots.len() - 1
    }

    pub(super) fn enter_slot(&mut self, slot: usize) {
        let (at, index) = (self.len(), self.mark_count);
        if let Some(slot) = self.slots.get_mut(slot)
            && !slot.is_entered
        {
            *slot = Slot {
                letters: at..at,
                marks: index..index,
                is_entered: true,
                is_reported: slot.is_reported,
            };
        }
    }

    pub(super) fn leave_slot(&mut self, slot: usize) {
        let (at, index) = (self.len(), self.mark_count);
        if let Some(slot) = self.slots.get_mut(slot) {
            slot.letters.end = at;
            slot.marks.end = index;
        }
    }

    /// Up to `count` letters from `start`.
    pub(super) fn letters_behind(&self, start: usize, count: usize) -> &[char] {
        let rest = self.letters.get(start..).unwrap_or_default();
        rest.get(..count).unwrap_or(rest)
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
        let mut is_lost = vec![false; self.mark_count];
        let mut places = Vec::with_capacity(self.len() + 1);
        let mut from = 0;
        for slot in &lost {
            if let Some(marks) = is_lost.get_mut(slot.marks.clone()) {
                marks.fill(true);
            }
            kept.keep(self, from..slot.letters.start, &mut places);
            from = from.max(slot.letters.end);
            places.resize(from, kept.len());
        }
        kept.keep(self, from..self.len(), &mut places);
        places.push(kept.len());
        let is_kept = |mark: &&Mark| is_lost.get(mark.index) == Some(&false);
        let moved = |mark: &Mark| Mark {
            at: places.get(mark.at).copied().unwrap_or_default(),
            ..*mark
        };
        for (key, marks) in &self.marks {
            let marks = marks.iter().filter(is_kept).map(moved).collect();
            kept.marks.insert(key.clone(), marks);
        }
        Cow::Owned(kept)
    }

    /// Adds the letters of `range` in `order`, and to `places` where each one stands now.
    fn keep(&mut self, order: &Self, range: Range<usize>, places: &mut Vec<usize>) {
        let letters = order.letters.get(range).unwrap_or_default();
        places.extend(self.len()..self.len() + letters.len());
        self.letters.extend(letters);
    }

    /// The slots that `source` lacks, in order.
    fn lost_in(&self, source: &Self) -> Vec<&Slot> {
        if !self.slots.iter().any(|slot| slot.is_reported) {
            return Vec::new();
        }
        let mut left: Vec<&Slot> = self.slots.iter().collect();
        // Of two slots with the same letters, the one without a report is the one in the source.
        left.sort_by_key(|slot| slot.is_reported);
        let mut found: Vec<&Slot> = source.slots.iter().collect();
        // Two slots can have the same letters, so those behind them are compared too.
        for rest in [REST, 0] {
            let mut texts: HashMap<_, VecDeque<&Slot>> = HashMap::new();
            for slot in found {
                let slots = texts.entry(source.text_of(slot, rest)).or_default();
                slots.push_back(slot);
            }
            left.retain(|slot| {
                let slots = texts.get_mut(&self.text_of(slot, rest));
                slots.and_then(VecDeque::pop_front).is_none()
            });
            found = texts.into_values().flatten().collect();
            found.sort_by_key(|slot| slot.letters.start);
        }
        left.retain(|slot| slot.is_reported);
        left.sort_by_key(|slot| slot.letters.start);
        left
    }

    /// The letters of `slot`, and up to `rest` ones behind it.
    fn text_of(&self, slot: &Slot, rest: usize) -> (&[char], &[char]) {
        let letters = self.letters.get(slot.letters.clone()).unwrap_or_default();
        (letters, self.letters_behind(slot.letters.end, rest))
    }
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
pub(in crate::write) struct SharedLetters {
    /// How many shared letters stand before each letter and before the end.
    left: Vec<usize>,
    right: Vec<usize>,
}

impl SharedLetters {
    pub(in crate::write) fn of(left: &[char], right: &[char]) -> Self {
        let mut shared = Self {
            left: vec![0; left.len() + 1],
            right: vec![0; right.len() + 1],
        };
        let all = Gap {
            from: 0,
            to: left.len(),
            start: 0,
            end: right.len(),
        };
        let all = shared.share_start((left, right), all);
        let mut gaps = vec![shared.share_end((left, right), all, LONGEST_GROUP)];
        for size in GROUPS {
            let mut rest = Vec::new();
            for gap in gaps {
                shared.match_groups((left, right), gap, size, &mut rest);
            }
            gaps = rest;
        }
        // Single letters come last: at the end of a gap, they often belong to a lost node.
        for gap in gaps {
            let gap = shared.share_start((left, right), gap);
            shared.share_end((left, right), gap, 1);
        }
        for counts in [&mut shared.left, &mut shared.right] {
            let mut before = 0;
            for count in counts {
                before += std::mem::replace(count, before);
            }
        }
        shared
    }

    /// How many shared letters stand before the place `at` of the left text, and whether one stands there.
    pub(in crate::write) fn left_place(&self, at: usize) -> (usize, bool) {
        place_in(&self.left, at)
    }

    /// [`Self::left_place`] for the right text.
    pub(in crate::write) fn right_place(&self, at: usize) -> (usize, bool) {
        place_in(&self.right, at)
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

    /// Shares the letters that both texts of `gap` end with if there are `least` of them, and gives what is left.
    fn share_end(&mut self, (left, right): (&[char], &[char]), gap: Gap, least: usize) -> Gap {
        let mut rest = gap;
        while rest.is_open() && left.get(rest.to - 1) == right.get(rest.end - 1) {
            rest.to -= 1;
            rest.end -= 1;
        }
        if gap.to - rest.to < least {
            return gap;
        }
        for (at, place) in (rest.to..gap.to).zip(rest.end..) {
            self.share(at, place);
        }
        rest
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

fn place_in(counts: &[usize], at: usize) -> (usize, bool) {
    let count = counts.get(at).copied().unwrap_or_default();
    (count, counts.get(at + 1).is_some_and(|next| *next > count))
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

/// Takes the marks that `found` lacks from `wanted`.
fn drop_lost(wanted: &mut Vec<Mark>, found: &[Mark], part: Part) {
    let mut surplus = wanted.len().saturating_sub(found.len());
    if surplus == 0 {
        return;
    }
    let mut stays = |is_gone: bool| {
        let is_lost = is_gone && surplus > 0;
        surplus -= usize::from(is_lost);
        !is_lost
    };
    let kinds: HashSet<_> = found.iter().map(Mark::kind).collect();
    wanted.retain(|mark| stays(mark.owner.is_some() && !kinds.contains(&mark.kind())));
    // The parse joins an attribute with the same ones behind it.
    let mut hosted_at = None;
    wanted.retain(|mark| {
        if mark.owner.is_some() {
            hosted_at = Some(mark.at);
        }
        let is_joined = mark.owner.is_none() && hosted_at == Some(mark.at);
        stays(part == Part::Attribute && is_joined)
    });
    drop_nodes(wanted, surplus);
}

/// The owners in `found` that stand where `wanted` has a text. Only a lost raw node leaves its format in a text.
fn owners_at_texts(mut wanted: Vec<Mark>, mut found: Vec<Mark>, part: Part) -> Vec<usize> {
    if part != Part::Raw && text_count(&found) >= text_count(&wanted) {
        return Vec::new();
    }
    let extra = found.len().saturating_sub(wanted.len());
    drop_lost(&mut wanted, &found, part);
    found.reverse();
    drop_nodes(&mut found, extra);
    let pairs = wanted.iter().zip(found.iter().rev());
    pairs
        .filter(|(text, _)| text.owner.is_none())
        .filter_map(|(_, mark)| mark.owner)
        .map(|(place, _)| place)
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
        let mut known = self.known.borrow_mut();
        if !known.contains_key(key) {
            known.insert(key.to_string(), self.compare(key, construct.part));
        }
        let owners = known.get(key);
        owners.is_some_and(|owners| owners.contains(&construct.place))
    }

    fn compare(&self, key: &str, part: Part) -> HashSet<usize> {
        let (tree, source) = (&self.tree, self.source);
        if text_count(tree.of(key)) == 0 {
            return HashSet::new();
        }
        let shared = self
            .shared
            .get_or_init(|| SharedLetters::of(&tree.letters, &source.letters));
        let mut wanted = by_place(tree.of(key), &shared.left);
        let found = by_place(source.of(key), &shared.right);
        found
            .into_iter()
            .flat_map(|(place, marks)| {
                owners_at_texts(wanted.remove(&place).unwrap_or_default(), marks, part)
            })
            .collect()
    }
}
