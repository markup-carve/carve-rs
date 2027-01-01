//! C2-W-069, C2-W-117: an emphasis or strong that does not read back as it was written takes its other form, bare or
//! braced, where a parse of the whole group proves that form better. Every other group keeps its spelling.

use super::groups::{group_source, node_changes, write_group_rounds};
use super::node::{N, children, for_each_slot, id, kind, span};
use super::repair::SavedGroup;
use super::state::{Loss, Writer};
use super::{
    Entry, GroupReads, blocks, loss_entry, reset_lines, selected_edges, stage_b, without_live_text,
};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::grammar::ch;
use serde_json::json;
use std::collections::HashMap;

/// How often the pairs that still misread get their other form: a pair inside another shows its own fault only once
/// the outer one reads back.
const MAX_STEPS: usize = 3;
/// C2-W-133: the part of the document's repair budget that these trials may spend. It is theirs alone, so they leave
/// no later group without a repair.
const WORK_SHARE: usize = 4;
/// A trial parses its group at least this often.
const TRIAL_READS: usize = 4;

/// The emphasis and strong whose form a parse of their group decides.
#[derive(Clone, Default)]
pub(super) struct PairForms {
    /// Whether the pair is braced, for each that does not take the form of C2-W-069.
    pub(super) braces: AddrMap<usize, bool>,
    /// The last write of each pair of the group that holds its own mark.
    written: AddrMap<usize, Pair>,
    /// Every pair of the group in the order of the writes, a pair behind those it holds.
    log: Vec<usize>,
    /// The characters that the trials of the document parsed.
    work: usize,
}

/// How a pair was written.
#[derive(Clone)]
struct Pair {
    spelling: String,
    /// How many pairs it holds.
    inner: usize,
}

/// The group under trial and where its losses start.
#[derive(Clone, Copy)]
struct Place<'t, 'r> {
    doc: N<'t>,
    from: usize,
    group: Arr<'t>,
    first: bool,
    reported: usize,
    reads: GroupReads<'r>,
}

/// One spelling of the group before it is read.
struct Written<'t> {
    saved: SavedGroup<'t>,
    losses: Vec<Loss>,
    pairs: AddrMap<usize, Pair>,
}

/// One spelling of the group and how it reads back.
struct Spelled<'t> {
    saved: SavedGroup<'t>,
    losses: Vec<Loss>,
    braces: AddrMap<usize, bool>,
    /// The pairs with their own mark in their content, and whether each reads back whole.
    whole: AddrMap<usize, bool>,
    /// The nodes that the parse misses or adds.
    changes: u64,
}

impl Spelled<'_> {
    /// Whether this spelling loses nothing that `other` keeps.
    fn keeps_all_of(&self, other: &Self) -> bool {
        let refused = self.losses.iter().any(|loss| loss.code == "writer-refused");
        !refused
            && self.losses.len() <= other.losses.len()
            && self.changes <= other.changes
            && (other.whole.iter()).all(|(pair, whole)| !whole || self.is_whole(*pair))
    }

    fn is_whole(&self, pair: usize) -> bool {
        self.whole.get(&pair) == Some(&true)
    }
}

/// Gives the pairs of the settled group that misread their other form, where the group then reads back better.
pub(super) fn settle_pair_forms<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    (from, to): (usize, usize),
    (first, reported): (bool, usize),
    reads: GroupReads<'_>,
) {
    let pairs = w.pair_forms.take_written();
    if pairs.is_empty() || w.authored.is_some() || w.sp.losses.len() <= reported {
        return;
    }
    let group = children(doc).slice(from, to).unwrap_or_else(Arr::empty);
    let place = Place {
        doc,
        from,
        group,
        first,
        reported,
        reads,
    };
    let spent = w.work_chars;
    let limit = w.work_limit.min(w.work_cap);
    let before = (limit - limit / WORK_SHARE).saturating_add(w.pair_forms.work);
    w.work_chars = before;
    if !place.reads_back(w, &pairs) {
        place.settle(w);
    }
    w.pair_forms.work += w.work_chars.saturating_sub(before);
    w.work_chars = spent;
    w.pair_forms.take_written();
}

impl<'t> Place<'t, '_> {
    fn settle(self, w: &mut Writer<'t>) {
        let settlement = w.settlement;
        let Some(mut best) = self.read(w) else {
            return;
        };
        let mut tried = AddrSet::default();
        let mut is_settled = true;
        for _ in 0..MAX_STEPS {
            let wrong = self.outermost_wrong(&best, &tried);
            if wrong.is_empty() {
                break;
            }
            tried.extend(wrong.iter().copied());
            let mut switched = wrong;
            // The pairs that the other form does not mend keep theirs, and the rest is read without them.
            for _ in 0..2 {
                let Some(trial) = self.spell(w, &best, &switched) else {
                    is_settled = false;
                    break;
                };
                let asked = switched.len();
                switched.retain(|pair| trial.is_whole(*pair));
                is_settled = switched.len() == asked && trial.keeps_all_of(&best);
                if is_settled {
                    best = trial;
                }
                if is_settled || switched.is_empty() || switched.len() == asked {
                    break;
                }
            }
        }
        if !is_settled {
            self.restore(w, best);
            w.settlement = settlement;
        }
    }

    fn restore(self, w: &mut Writer<'t>, spelled: Spelled<'t>) {
        spelled.saved.restore(w, self.reported, self.group);
        w.sp.losses.extend(spelled.losses);
        w.pair_forms.braces = spelled.braces;
        selected_edges::record(w, self.group);
    }

    /// Whether the settled spelling holds `pairs`, as the last write of each gave it. Most groups need no more.
    fn reads_back(self, w: &mut Writer<'t>, pairs: &AddrMap<usize, Pair>) -> bool {
        let source = self.source(w);
        let held = self.whole(w, pairs, source);
        held.values().all(|whole| *whole)
    }

    fn source(self, w: &Writer<'_>) -> String {
        group_source(w, self.first && !w.blank_first)
    }

    /// The group with the pairs `switched` of `base` in their other form.
    fn spell(
        self,
        w: &mut Writer<'t>,
        base: &Spelled<'t>,
        switched: &[usize],
    ) -> Option<Spelled<'t>> {
        SavedGroup::unwritten(w).restore(w, self.reported, self.group);
        w.pair_forms.braces.clone_from(&base.braces);
        for pair in switched {
            let braced = base.saved.is_braced(*pair) || base.braces.get(pair) == Some(&true);
            w.pair_forms.braces.insert(*pair, !braced);
        }
        write_group_rounds(
            w,
            self.doc,
            self.from,
            self.first,
            self.reported,
            self.reads,
        );
        self.read(w)
    }

    /// Reads the spelling in `w` back as the document will hold it: the last step of a write with a loss escapes what
    /// no node of the tree stands for.
    fn read(self, w: &mut Writer<'t>) -> Option<Spelled<'t>> {
        let Written {
            saved,
            losses,
            pairs,
        } = self.written(w)?;
        let source = self.source(w);
        let blocks: Vec<_> = self.group.iter().map(V::to_value).collect();
        let tree = json!({"type": "document", "children": blocks});
        let source = without_live_text(V::Json(&tree), source, &self.entries(&losses));
        Some(Spelled {
            whole: self.whole(w, &pairs, source.clone()),
            changes: node_changes(w, self.group, source, self.reads),
            braces: w.pair_forms.braces.clone(),
            saved,
            losses,
        })
    }

    /// Whether the parse of `source` holds each of `pairs`.
    fn whole(
        self,
        w: &mut Writer<'t>,
        pairs: &AddrMap<usize, Pair>,
        source: String,
    ) -> AddrMap<usize, bool> {
        let text = source.clone();
        (self.reads).read(w, source, |_, parsed| whole_pairs(pairs, parsed, &text))
    }

    /// `losses` with their paths in a document of the group alone.
    fn entries(self, losses: &[Loss]) -> Vec<Entry> {
        let wanted: AddrSet<_> = losses.iter().filter_map(|loss| loss.node).collect();
        let mut places = AddrMap::default();
        for (at, node) in self.group.iter().enumerate() {
            let below = super::node::places(node, &wanted).into_iter();
            places.extend(below.map(|(node, (path, _))| (node, format!("/children/{at}{path}"))));
        }
        let entry = |loss: &Loss| {
            let path = places.get(&loss.node?)?.clone() + loss.step.as_deref().unwrap_or("");
            Some(Entry {
                holds_fallback: loss.holds_fallback,
                ..loss_entry(loss.code, loss.message.clone(), path, None)
            })
        };
        losses.iter().filter_map(entry).collect()
    }

    /// The spelling in `w`, with that of each pair that holds its own mark. `None` past the budget, or where a write of
    /// the tree does not give its lines.
    fn written(self, w: &mut Writer<'t>) -> Option<Written<'t>> {
        let chars: usize = w.lines.iter().map(|line| line.len() + 1).sum();
        if !stage_b::budget_covers(w, chars.saturating_mul(TRIAL_READS)) {
            return None;
        }
        let saved = SavedGroup::new(w, self.group);
        let losses =
            w.sp.losses
                .get(self.reported..)
                .unwrap_or_default()
                .to_vec();
        let earlier = w.boundaries.take();
        w.pair_forms.take_written();
        reset_lines(w);
        blocks::write_blocks(w, self.group, "", 0, false);
        let pairs = w.pair_forms.take_written();
        let is_same = w.lines == saved.lines();
        saved.clone().restore(w, self.reported, self.group);
        w.sp.losses.extend_from_slice(&losses);
        w.boundaries = earlier;
        is_same.then_some(Written {
            saved,
            losses,
            pairs,
        })
    }

    /// The untried pairs that misread and stand in no other such pair. Inside one that no form mends nothing is switched,
    /// as the tree does not read back there.
    fn outermost_wrong(self, spelled: &Spelled<'t>, tried: &AddrSet<usize>) -> Vec<usize> {
        let mut wrong = Vec::new();
        let mut pending: Vec<_> = self.group.iter().collect();
        while let Some(node) = pending.pop() {
            let pair = id(node);
            if spelled.whole.get(&pair) == Some(&false) {
                wrong.extend((!tried.contains(&pair)).then_some(pair));
                continue;
            }
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
        wrong
    }
}

/// Whether the parse of `source` holds each of the written `pairs` from its opener to its closer, with no pair in it
/// that the tree lacks. Pairs of one spelling count together.
fn whole_pairs(pairs: &AddrMap<usize, Pair>, parsed: V<'_>, source: &str) -> AddrMap<usize, bool> {
    let keys: Vec<_> = (pairs.iter())
        .map(|(id, pair)| (*id, unprefixed(&pair.spelling), pair.inner))
        .collect();
    let mut missing: HashMap<&str, (i64, usize)> = HashMap::new();
    for (_, key, inner) in &keys {
        missing.entry(key).or_insert((0, *inner)).0 += 1;
    }
    let mut pending = vec![parsed];
    while let Some(node) = pending.pop() {
        if let Some((count, inner)) = pair_spelling(node, source)
            .and_then(|spelling| missing.get_mut(unprefixed(spelling).as_str()))
            && inner_pairs(node) <= *inner
        {
            *count -= 1;
        }
        for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    let whole = |key: &str| missing.get(key).is_some_and(|(count, _)| *count <= 0);
    (keys.iter())
        .map(|(id, key, _)| (*id, whole(key)))
        .collect()
}

/// How many pairs `node` holds.
fn inner_pairs(node: V<'_>) -> usize {
    let mut count = 0;
    let mut pending = vec![node];
    while let Some(outer) = pending.pop() {
        for_each_slot(outer, false, &mut |slot, _, _| {
            count += slot.iter().filter(|inner| is_pair(*inner)).count();
            pending.extend(slot.iter());
        });
    }
    count
}

fn is_pair(node: V<'_>) -> bool {
    matches!(kind(node), NodeKind::Emphasis | NodeKind::Strong)
}

/// The source of a parsed pair without its attributes.
fn pair_spelling<'s>(node: V<'_>, source: &'s str) -> Option<&'s str> {
    if !is_pair(node) {
        return None;
    }
    let (start, _) = span(node)?;
    let (_, content_end) = span(children(node).last()?)?;
    let is_braced = source.get(start..)?.starts_with(ch::LBRACE);
    source.get(start..content_end + if is_braced { 2 } else { 1 })
}

/// `spelling` without what its container writes before its later lines, and without its backslashes: the last step of
/// the write adds some.
fn unprefixed(spelling: &str) -> String {
    let mut lines = spelling.split('\n');
    let mut out = lines.next().unwrap_or_default().replace('\\', "");
    for line in lines {
        out.push('\n');
        out.push_str(&line.trim_start_matches([' ', '\t', '>']).replace('\\', ""));
    }
    out
}

impl PairForms {
    /// Where the pairs begin that a pair about to be written holds.
    pub(super) fn mark(&self) -> usize {
        self.log.len()
    }

    /// Notes the pair `node`, written as `spelling` with the delimiter `mark`. Its content began at `from` in the log.
    pub(super) fn note(&mut self, node: V<'_>, spelling: &str, mark: char, from: usize) {
        let opener = if spelling.starts_with(ch::LBRACE) {
            2
        } else {
            1
        };
        let content = spelling.get(opener..spelling.len() - opener);
        if content.is_some_and(|content| content.contains(mark)) {
            let held: AddrSet<_> = self.log.iter().skip(from).copied().collect();
            let pair = Pair {
                spelling: spelling.to_string(),
                inner: held.len(),
            };
            self.written.insert(id(node), pair);
        }
        self.log.push(id(node));
    }

    /// Forgets the writes of earlier groups.
    pub(super) fn start_group(&mut self) {
        self.take_written();
    }

    fn take_written(&mut self) -> AddrMap<usize, Pair> {
        self.log.clear();
        std::mem::take(&mut self.written)
    }
}
