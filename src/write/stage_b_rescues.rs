//! The C2-W-088 rescue candidates after the reported-openers-only fallback: quote-aware, depth-cap and kind.

use super::super::check::{Check, later_closers};
use super::super::node::{N, dash_width, for_each_slot, id, text};
use super::super::state::Writer;
use super::super::{
    GroupReads, Round, SavedGroup, blocks, compare_group, escape_kinds, reset_lines,
};
use super::{brackets, cap_openers, capped, crowded, may_parse};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{byte, ch};
use crate::write::node::kind;
use std::collections::HashSet;

pub(super) fn quote_rescue<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: &mut Round<'_>,
    fallback: &Check<'t>,
) -> bool {
    if !w.lines.iter().any(|line| line.contains(ch::OUTPUT_QUOTE)) {
        return false;
    }
    let quotes = QuotedOpeners::scan(group);
    if !quotes.found || (quotes.escapes.is_empty() && fallback.constructs.is_empty()) {
        return false;
    }
    let saved = SavedGroup::new(w, group);
    for (node, at) in quotes.escapes.iter().chain(fallback.constructs.iter()) {
        w.add_escape(*node, *at);
    }
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return true;
    }
    let _ = compare_group(w, doc, group, first, round);
    if round.equal {
        return true;
    }
    saved.restore(w, w.sp.losses.len(), group);
    false
}

/// The apparent attribute values `{key="..."` of a group's text: whether there is one, and the quote of each whose
/// value runs into a brace, the repair position. Traverses slots, not JSON fields.
#[derive(Default)]
struct QuotedOpeners<'t> {
    found: bool,
    escapes: Vec<(N<'t>, usize)>,
}

impl<'t> QuotedOpeners<'t> {
    fn scan(group: Arr<'t>) -> Self {
        let mut out = Self::default();
        let mut pending: Vec<_> = group.iter().collect();
        while let Some(node) = pending.pop() {
            if kind(node) == NodeKind::Text {
                out.scan_text(node);
                continue;
            }
            super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
                pending.extend(slot.iter());
            });
        }
        out
    }

    fn scan_text(&mut self, node: N<'t>) {
        let value = text(node);
        for (brace, _) in value.match_indices(ch::LBRACE) {
            if let Some((quote, runs_into_brace)) = quote_before_value_brace(value, brace) {
                self.found = true;
                if runs_into_brace {
                    self.escapes.push((node, quote));
                }
            }
        }
    }
}

/// The quote of an apparent value `key="` behind the brace at `brace`, and whether the value reaches another brace
/// before its closing quote. Each scan stops at the next brace or quote, so the work stays linear.
fn quote_before_value_brace(value: &str, brace: usize) -> Option<(usize, bool)> {
    let b = value.as_bytes();
    let key_start = brace + 1;
    let key_end = key_start
        + b.get(key_start..)?
            .iter()
            .take_while(|c| {
                !matches!(
                    **c,
                    b' ' | b'\t' | byte::ASSIGN | byte::LBRACE | byte::OUTPUT_QUOTE
                )
            })
            .count();
    if !super::super::attrs::is_key(value.get(key_start..key_end)?) {
        return None;
    }
    let blanks = |from: usize| {
        from + b.get(from..).map_or(0, |r| {
            r.iter().take_while(|c| matches!(c, b' ' | b'\t')).count()
        })
    };
    let at = blanks(key_end);
    if b.get(at) != Some(&byte::ASSIGN) {
        return None;
    }
    let quote = blanks(at + 1);
    if b.get(quote) != Some(&byte::OUTPUT_QUOTE) {
        return None;
    }
    let end = quote
        + 1
        + b.get(quote + 1..)?
            .iter()
            .take_while(|c| !matches!(**c, byte::OUTPUT_QUOTE | byte::LBRACE))
            .count();
    Some((quote, b.get(end) == Some(&byte::LBRACE)))
}

pub(super) fn depth_rescue<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: &mut Round<'_>,
    bulk: &SavedGroup<'t>,
    losses: usize,
) -> bool {
    let runs = brackets::capped(group);
    let openers = cap_openers::needed(group);
    if runs.is_empty() && openers.is_empty() {
        return false;
    }
    let saved = SavedGroup::new(w, group);
    bulk.clone().restore(w, losses, group);
    for (node, at) in runs {
        w.add_escape(node, at);
    }
    for (node, at) in openers {
        w.add_escape(node, at);
    }
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return true;
    }
    let _ = compare_group(w, doc, group, first, round);
    if round.equal {
        return true;
    }
    saved.restore(w, losses, group);
    false
}

/// What the kind rescue of C2-W-088 starts from beside the bulk candidate.
#[derive(Clone)]
pub(super) struct RescueSeed<'t> {
    /// The reported openers, whose kinds are escaped everywhere in their leaf block (carve#7872).
    kinds: Vec<(N<'t>, usize)>,
    /// The C2-W-125 repairs the failed verify and fallback parses asked for (carve#7876).
    repairs: Vec<(N<'t>, usize)>,
    /// The braced forms (C2-W-069, C2-W-070) those parses asked for (carve#7876).
    forms: Vec<N<'t>>,
    /// The backslashes before the signs that a run of text joins, which no parse reports (C2-W-090).
    pub(super) heads: Vec<(N<'t>, usize)>,
}

impl<'t> RescueSeed<'t> {
    /// The bare openers `reported`, the constructs of the failed verify and fallback parses, and the line openers
    /// of all three, which carve-rs keeps out of the constructs. As in carve-js the rescue gives them no line kind.
    /// `repairs` are the verify repairs the fallback took.
    pub(super) fn new(
        parses: [&Check<'t>; 3],
        reported: &[(N<'t>, usize)],
        repairs: Vec<(N<'t>, usize)>,
    ) -> Self {
        let [_, verified, fallback] = parses;
        let lines = parses.into_iter().flat_map(|check| {
            check.escapes.iter().filter(|(node, at)| {
                let key = (id(*node), *at);
                check.line_escapes.contains(&key) && !check.own_escapes.contains(&key)
            })
        });
        let kinds = reported
            .iter()
            .chain(&verified.constructs)
            .chain(&fallback.constructs)
            .chain(lines)
            .copied()
            .collect();
        let mut seed = Self {
            kinds,
            repairs,
            forms: Vec::new(),
            heads: Vec::new(),
        };
        seed.repairs.extend(requested_escapes(fallback));
        let mut held = HashSet::new();
        for node in verified.forms.iter().chain(&fallback.forms) {
            if held.insert(id(*node)) {
                seed.forms.push(*node);
            }
        }
        seed
    }

    /// Regrouping can hide later C2-W-125 case four boundaries from the comparison.
    pub(super) fn collect_dash_repairs(&mut self, group: Arr<'t>) {
        let mut pending: Vec<_> = group.iter().collect();
        while let Some(node) = pending.pop() {
            for_each_slot(node, false, &mut |slot, _, _| {
                let mut after_dash = false;
                for child in slot {
                    if after_dash
                        && kind(child) == NodeKind::Text
                        && text(child).starts_with(ch::HYPHEN)
                    {
                        self.repairs.push((child, 0));
                    }
                    after_dash = dash_width(child).is_some();
                    pending.push(child);
                }
            });
        }
    }

    fn is_empty(&self) -> bool {
        self.kinds.is_empty()
            && self.repairs.is_empty()
            && self.forms.is_empty()
            && self.heads.is_empty()
    }
}

/// The repairs a failed parse asks for, without the escapes of its constructs, which give a kind.
fn requested_escapes<'c, 't>(check: &'c Check<'t>) -> impl Iterator<Item = (N<'t>, usize)> + 'c {
    let constructs: HashSet<_> = check
        .constructs
        .iter()
        .map(|(node, at)| (id(*node), *at))
        .collect();
    check
        .escapes
        .iter()
        .copied()
        .filter(move |(node, at)| !constructs.contains(&(id(*node), *at)))
}

/// A kind rescue that waits for the authored-block fallback of its group (carve#7879).
#[derive(Clone)]
pub(in crate::write) struct DeferredKindRescue<'t> {
    host: usize,
    bulk: SavedGroup<'t>,
    seed: RescueSeed<'t>,
}

impl DeferredKindRescue<'_> {
    /// A sign needs a backslash that no parse reports, so the group tries its authored source first (CC-8484).
    pub(in crate::write) fn spells_joined_signs(&self) -> bool {
        !self.seed.heads.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KindRescue {
    Kept,
    Refused,
    Failed,
}

/// C2-W-088 (carve#7872): with an authored source the kind rescue runs only after the authored-block fallback has
/// failed, so a form that reads back keeps its bytes. True when the group is settled here.
pub(super) fn kind_rescue_now_or_later<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
    bulk: SavedGroup<'t>,
    seed: RescueSeed<'t>,
) -> bool {
    if w.authored.is_none() && w.facts.is_none() {
        return kind_rescue(w, (doc, group, first), round, bulk, &seed) != KindRescue::Failed;
    }
    if let Some(host) = group.first().filter(|_| !seed.is_empty()) {
        w.waiting.kind = Some(DeferredKindRescue {
            host: id(host),
            bulk,
            seed,
        });
    }
    false
}

/// C2-W-088: the deferred kind rescue of a group whose authored-block fallback did not read back either. True when
/// it reads back; the caller takes the reported losses back.
pub(in crate::write) fn deferred_kind_rescue<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reads: GroupReads<'_>,
    rescue: DeferredKindRescue<'t>,
) -> bool {
    if group.first().map(id) != Some(rescue.host) {
        return false;
    }
    let mut round = Round {
        chunks: reads.kept,
        reads: reads.reads,
        last: None,
        try_authored: false,
        source: None,
        equal: false,
        rescue: false,
    };
    kind_rescue(
        w,
        (doc, group, first),
        &mut round,
        rescue.bulk,
        &rescue.seed,
    ) == KindRescue::Kept
}

/// C2-W-088: the bulk candidate plus every potential opener of every kind the bare, verify or fallback parse
/// reported (carve#7872), with the repairs and braced forms those parses asked for. Each failed parse adds what it
/// asks for, until the candidate reads back or a round asks for nothing new (carve#7876).
fn kind_rescue<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
    bulk: SavedGroup<'t>,
    seed: &RescueSeed<'t>,
) -> KindRescue {
    if seed.is_empty() {
        return KindRescue::Failed;
    }
    let losses = w.sp.losses.len();
    let saved = SavedGroup::new(w, group);
    bulk.restore(w, losses, group);
    // The bare round drops trials it already counted as tried, so each node starts its repair rows again.
    for node in super::super::repair::group_node_ids(w, group).iter() {
        w.sp.attempts.remove(node);
    }
    let mut check = Check::seeded(&seed.kinds);
    escape_kinds(w, &mut check, group);
    for (node, at) in check.escapes.iter().chain(&seed.repairs).chain(&seed.heads) {
        w.add_escape(*node, *at);
    }
    for node in &seed.forms {
        w.add_form(id(*node));
    }
    let mut skip = capped::Skip::new(brackets::reaches_cap(group));
    loop {
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        if !may_parse(w, group, first) {
            return KindRescue::Refused;
        }
        round.rescue = true;
        let failed = compare_group(w, doc, group, first, round);
        round.rescue = false;
        if round.equal {
            return KindRescue::Kept;
        }
        match skip.ahead(w, (doc, group, first), round, &failed) {
            capped::Ahead::Kept => return KindRescue::Kept,
            capped::Ahead::Moved(_) => continue,
            capped::Ahead::Stayed => {}
            capped::Ahead::Refused => return KindRescue::Refused,
        }
        if !add_requested(w, group, &failed, round.last) {
            break;
        }
    }
    saved.restore(w, losses, group);
    crowded_rescue(w, (doc, group, first), round)
}

/// C2-I-118: the last rescue, the reported-openers-only candidate with the openers of [`crowded::openers`] escaped. The
/// kind rescue also escapes the `^[` that a caret label of the tree needs open (C2-I-089), so it fails there.
fn crowded_rescue<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
) -> KindRescue {
    let openers = crowded::openers(w, group);
    if openers.is_empty() {
        return KindRescue::Failed;
    }
    let losses = w.sp.losses.len();
    let saved = SavedGroup::new(w, group);
    for (node, at) in openers {
        w.add_escape(node, at);
    }
    loop {
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        if !may_parse(w, group, first) {
            return KindRescue::Refused;
        }
        round.rescue = true;
        let failed = compare_group(w, doc, group, first, round);
        round.rescue = false;
        if round.equal {
            return KindRescue::Kept;
        }
        let mut added = false;
        for &(node, at) in &failed.escapes {
            if w.escapes_of(node).binary_search(&at).is_err() {
                w.add_escape(node, at);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    saved.restore(w, losses, group);
    KindRescue::Failed
}

/// Adds the repairs, forms and kinds a failed rescue parse asks for; false where it asks for nothing the candidate
/// lacks. A kind it reports newly is escaped at every potential opener of its leaf block (carve-js#6427).
pub(super) fn add_requested<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    failed: &Check<'t>,
    parsed: Option<V<'_>>,
) -> bool {
    // Read against the escapes the failed parse was written with, before this round adds any.
    let later = later_closers(w, failed, parsed, group);
    let mut added = false;
    let mut kinds = Check::seeded(&failed.constructs);
    escape_kinds(w, &mut kinds, group);
    for (node, at) in kinds
        .escapes
        .iter()
        .copied()
        .chain(requested_escapes(failed))
    {
        if w.escapes_of(node).binary_search(&at).is_err() {
            w.add_escape(node, at);
            added = true;
        }
    }
    for node in &failed.forms {
        if w.form(*node) == 0 {
            w.add_form(id(*node));
            added = true;
        }
    }
    for (node, at) in later {
        if w.escapes_of(node).binary_search(&at).is_err() {
            w.add_escape(node, at);
            added = true;
        }
    }
    added
}
