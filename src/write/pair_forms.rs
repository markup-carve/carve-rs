//! C2-W-069, C2-W-117: an emphasis or strong that does not read back as it was written takes its other form, bare or
//! braced, where a parse of the whole group proves that form better. Every other group keeps its spelling.

use super::groups::{group_source, node_differences, write_group_rounds};
use super::node::{N, children, for_each_slot, id};
use super::pair_losses::KnownLosses;
use super::pair_nodes::{Content, ReadNodes};
use super::pair_places::{Places, Signs};
use super::pair_spans::{Fit, Held, Pair, delimiters, fits, seem_whole};
use super::repair::{SavedGroup, WORK_FACTOR};
use super::source_places::opens_all_sources;
use super::state::{Loss, Settlement, Writer};
use super::stray_code::holds_stand_in;
use super::{
    Entry, GroupReads, blocks, loss_entry, reset_lines, selected_edges, stage_b, without_live_text,
};
use crate::api::WriterMark;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use serde_json::json;
use std::collections::HashMap;

/// How often the pairs that still misread get their other form: a pair inside another shows its own fault only once
/// the outer one reads back.
const MAX_STEPS: usize = 3;
/// C2-W-133: these trials may spend one part in this many of the document's repair budget.
const WORK_SHARE: usize = 4;
/// A trial parses its group at least this often.
const TRIAL_READS: usize = 5;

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
    places: Places<'t>,
}

/// One spelling of the group and how it reads back.
struct Spelled<'t> {
    saved: SavedGroup<'t>,
    losses: Vec<Loss>,
    braces: AddrMap<usize, bool>,
    fits: AddrMap<usize, Fit>,
    nodes: ReadNodes,
    /// The nodes that the parse misses, or adds below zero, by [`node_differences`].
    differences: HashMap<u64, i64>,
    settlement: Settlement,
}

impl Spelled<'_> {
    /// Whether this spelling loses nothing that `other` keeps.
    fn keeps_all_of(&self, other: &Self) -> bool {
        let refused = self.losses.iter().any(|loss| loss.code == "writer-refused");
        !refused
            && self.losses.len() <= other.losses.len()
            && self.changes() <= other.changes()
            && self.nodes.hold_all_of(&other.nodes)
            && (self.differences.iter())
                .all(|(node, count)| *count <= 0 || other.differences.get(node) >= Some(count))
            && (other.fits.iter()).all(|(pair, fit)| self.keeps(*pair, *fit))
    }

    fn changes(&self) -> u64 {
        (self.differences.values())
            .map(|count| count.unsigned_abs())
            .sum()
    }

    /// Whether the parse holds the node `id` of the key `key`.
    fn holds(&self, id: usize, key: u64) -> bool {
        self.fits.get(&id).map_or_else(
            || {
                self.differences
                    .get(&key)
                    .is_none_or(|missing| *missing <= 0)
            },
            |fit| fit.is_whole(),
        )
    }

    fn lost_pairs(&self) -> impl Iterator<Item = usize> {
        (self.fits.iter())
            .filter(|(_, fit)| !fit.is_whole())
            .map(|(pair, _)| *pair)
    }

    /// Whether `pair` is as whole as with `other`. One that no form mends still holds the content behind its opener.
    fn keeps(&self, pair: usize, other: Fit) -> bool {
        let fit = self.fits.get(&pair);
        fit.is_some_and(|fit| fit.held >= other.held.min(Held::Whole))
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
    if pairs.is_empty()
        || w.authored.is_some()
        || w.pair_forms.is_fallback
        || w.sp.losses.len() <= reported
    {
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
    let source = place.source(w);
    if holds_stand_in(&source) {
        return;
    }
    let (spent, cap) = (w.work_chars, w.work_cap);
    w.work_cap = trial_cap(w, source.len());
    if stage_b::budget_covers(w, source.len()) && !place.seems_whole(w, &pairs, source) {
        place.settle(w);
    }
    w.pair_forms.work += w.work_chars.saturating_sub(spent);
    w.work_cap = cap;
    w.pair_forms.take_written();
}

/// C2-W-133: how far the trials of a group of `chars` characters may bring the repair work of the document. Beside their
/// own share they keep to the budget of the characters written so far, so each later group still has its own.
fn trial_cap(w: &Writer<'_>, chars: usize) -> usize {
    let limit = w.work_limit.min(w.work_cap);
    let share = (limit / WORK_SHARE).saturating_sub(w.pair_forms.work);
    let so_far = w.written_chars.saturating_add(chars);
    limit
        .min(w.work_chars.saturating_add(share))
        .min(so_far.saturating_mul(WORK_FACTOR))
}

/// Whether the budget covers a write of the group in `w`, which can parse on its own, and the reads of it.
fn covers_trial(w: &Writer<'_>) -> bool {
    let chars: usize = w.lines.iter().map(|line| line.len() + 1).sum();
    let reads = chars.saturating_mul(TRIAL_READS);
    stage_b::budget_covers(w, reads.saturating_add(w.pair_forms.write_work))
}

impl<'t> Place<'t, '_> {
    fn settle(self, w: &mut Writer<'t>) {
        let content = Content::of(self.group);
        let Some(mut best) = self.read(w, &content, false) else {
            return;
        };
        let known = KnownLosses::of(&best.losses, self.group);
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
                let Some(trial) = self.spell(w, &content, &best, &switched) else {
                    is_settled = false;
                    break;
                };
                let asked = switched.len();
                switched.retain(|pair| trial.fits.get(pair).is_some_and(|fit| fit.is_like_whole));
                is_settled = switched.len() == asked
                    && trial.keeps_all_of(&best)
                    && known.still_names(&trial.losses, self.group, trial.lost_pairs())
                    && known.allow(&trial.losses, |node, key| trial.holds(node, key))
                    && self.opens_sources(w);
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
        }
    }

    fn restore(self, w: &mut Writer<'t>, spelled: Spelled<'t>) {
        spelled.saved.restore(w, self.reported, self.group);
        w.sp.losses.extend(spelled.losses);
        w.pair_forms.braces = spelled.braces;
        w.settlement = spelled.settlement;
        selected_edges::record(w, self.group);
    }

    /// Whether the settled spelling seems to hold `pairs`. Most groups need no more.
    fn seems_whole(self, w: &mut Writer<'t>, pairs: &AddrMap<usize, Pair>, source: String) -> bool {
        let text = source.clone();
        (self.reads).read(w, source, |_, parsed| seem_whole(pairs, parsed, &text))
    }

    /// C2-X-023: whether each inline source of the spelling in `w` still opens at its place.
    fn opens_sources(self, w: &mut Writer<'t>) -> bool {
        let source = self.source(w);
        opens_all_sources(w, self.group, source, self.reads)
    }

    fn source(self, w: &Writer<'_>) -> String {
        group_source(w, self.first && !w.blank_first)
    }

    /// The group with the pairs `switched` of `base` in their other form.
    fn spell(
        self,
        w: &mut Writer<'t>,
        content: &Content,
        base: &Spelled<'t>,
        switched: &[usize],
    ) -> Option<Spelled<'t>> {
        if !covers_trial(w) {
            return None;
        }
        SavedGroup::unwritten(w).restore(w, self.reported, self.group);
        w.pair_forms.braces.clone_from(&base.braces);
        for pair in switched {
            let braced = base.fits.get(pair).is_some_and(|fit| fit.is_braced);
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
        self.read(w, content, true)
    }

    /// Reads the spelling in `w` back as the document will hold it. With `is_switched` the reports of attributes that the
    /// parse holds go.
    fn read(self, w: &mut Writer<'t>, content: &Content, is_switched: bool) -> Option<Spelled<'t>> {
        let Written {
            mut saved,
            mut losses,
            pairs,
            places,
        } = self.written(w)?;
        let written = self.source(w);
        let source = self.finished(w, written.clone(), &losses);
        let places = places.moved(&written, &source);
        let text = source.clone();
        let (fits, nodes) = (self.reads).read(w, source.clone(), |_, parsed| {
            let delimiters = delimiters(&pairs, &places);
            (
                fits(&pairs, &places, parsed, &text),
                content.read_in(children(parsed), &text, delimiters),
            )
        });
        let left = without_kept_attrs(&losses, &fits);
        if is_switched && left.len() < losses.len() && self.finished(w, written, &left) == source {
            losses = left;
            self.take_losses(w, &losses);
            saved = SavedGroup::new(w, self.group);
        }
        Some(Spelled {
            fits,
            nodes,
            differences: node_differences(w, self.group, source, self.reads),
            settlement: w.settlement,
            braces: w.pair_forms.braces.clone(),
            saved,
            losses,
        })
    }

    /// `source` after the last step of a write with `losses`, which escapes what no node of the tree stands for.
    fn finished(self, w: &mut Writer<'t>, source: String, losses: &[Loss]) -> String {
        let blocks: Vec<_> = self.group.iter().map(V::to_value).collect();
        let tree = json!({"type": "document", "children": blocks});
        w.work_chars = w.work_chars.saturating_add(source.len());
        without_live_text(V::Json(&tree), source, &self.entries(losses))
    }

    /// Leaves `losses` as those of the group.
    fn take_losses(self, w: &mut Writer<'t>, losses: &[Loss]) {
        let kept: AddrSet<_> = (losses.iter().filter(|loss| names_attrs(loss)))
            .filter_map(|loss| loss.node)
            .collect();
        for loss in w.sp.losses.split_off(self.reported) {
            if let Some(node) = loss.node.filter(|node| !kept.contains(node))
                && names_attrs(&loss)
            {
                w.sp.lost.remove_place(node, Some("attrs"));
                w.sp.lost_keys.remove(&node);
            }
        }
        w.sp.losses.extend_from_slice(losses);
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
                mark: if loss.holds_fallback {
                    WriterMark::Fallback
                } else {
                    WriterMark::None
                },
                ..loss_entry(loss.code, loss.message.clone(), path, None)
            })
        };
        losses.iter().filter_map(entry).collect()
    }

    /// The spelling in `w` with the place of each pair. `None` past the budget, or where a write of the tree with the signs
    /// does not give its lines.
    fn written(self, w: &mut Writer<'t>) -> Option<Written<'t>> {
        if !covers_trial(w) {
            return None;
        }
        let plain = self.source(w);
        let signs = Signs::of(self.group, &plain)?;
        let saved = SavedGroup::new(w, self.group);
        let losses =
            w.sp.losses
                .get(self.reported..)
                .unwrap_or_default()
                .to_vec();
        let earlier = w.boundaries.take();
        w.pair_forms.take_written();
        reset_lines(w);
        w.pair_forms.signs = Some(signs);
        blocks::write_blocks(w, self.group, "", 0, false);
        let signs = w.pair_forms.signs.take()?;
        let pairs = w.pair_forms.take_written();
        let delimiter = |pair: usize| pairs.get(&pair).map(Pair::delimiter);
        let (source, places) = signs.places(&self.source(w), delimiter);
        saved.clone().restore(w, self.reported, self.group);
        w.sp.losses.extend_from_slice(&losses);
        w.boundaries = earlier;
        (source == plain).then_some(Written {
            saved,
            losses,
            pairs,
            places,
        })
    }

    /// The untried pairs with their own mark that misread and stand in no other such pair. Inside one that no form mends nothing is switched,
    /// as the tree does not read back there.
    fn outermost_wrong(self, spelled: &Spelled<'t>, tried: &AddrSet<usize>) -> Vec<usize> {
        let mut wrong = Vec::new();
        let mut pending: Vec<_> = self.group.iter().collect();
        while let Some(node) = pending.pop() {
            let pair = id(node);
            if spelled
                .fits
                .get(&pair)
                .is_some_and(|fit| fit.holds_mark && !fit.is_like_whole)
            {
                wrong.extend((!tried.contains(&pair)).then_some(pair));
                continue;
            }
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
        wrong
    }
}

fn names_attrs(loss: &Loss) -> bool {
    let step = loss.step.as_deref().unwrap_or_default();
    step == "/attrs" || step.starts_with("/attrs/")
}

/// C2-W-117: `losses` without those of attributes that the parse holds.
fn without_kept_attrs(losses: &[Loss], fits: &AddrMap<usize, Fit>) -> Vec<Loss> {
    let is_kept = |loss: &&Loss| {
        let fit = loss.node.and_then(|node| fits.get(&node));
        !names_attrs(loss) || fit.is_none_or(|fit| fit.held < Held::WithAttrs)
    };
    losses.iter().filter(is_kept).cloned().collect()
}
