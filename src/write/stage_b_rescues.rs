//! The C2-W-088 rescue candidates after the reported-openers-only fallback: quote-aware, depth-cap and kind.

use super::super::check::Check;
use super::super::node::{N, id, text};
use super::super::state::Writer;
use super::super::{
    GroupReads, Round, SavedGroup, blocks, compare_group, escape_kinds, reset_lines,
};
use super::{brackets, may_parse};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::node::kind;

pub(super) fn quote_rescue<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: &mut Round<'_>,
    fallback: &Check<'t>,
) -> bool {
    if !w.lines.iter().any(|line| line.contains('"')) {
        return false;
    }
    let quotes = quoted_openers(group);
    if quotes.is_empty() && fallback.constructs.is_empty() {
        return false;
    }
    let saved = SavedGroup::new(w, group);
    for (node, at) in quotes.iter().chain(fallback.constructs.iter()) {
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

/// The quote after a key and equals sign is a repair position only when its
/// apparent value contains a brace opener. Traverse slots, not JSON fields.
fn quoted_openers(group: Arr<'_>) -> Vec<(N<'_>, usize)> {
    let mut out = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
            let value = text(node).as_bytes();
            for (at, &byte) in value.iter().enumerate() {
                if byte != b'{' {
                    continue;
                }
                let mut p = at + 1;
                let key = p;
                while value
                    .get(p)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    p += 1;
                }
                if key == p {
                    continue;
                }
                while matches!(value.get(p), Some(b' ' | b'\t')) {
                    p += 1;
                }
                if value.get(p) != Some(&b'=') {
                    continue;
                }
                p += 1;
                while matches!(value.get(p), Some(b' ' | b'\t')) {
                    p += 1;
                }
                if value.get(p) != Some(&b'"') {
                    continue;
                }
                let quote = p;
                p += 1;
                while value.get(p).is_some_and(|b| *b != b'"' && *b != b'{') {
                    p += 1;
                }
                if value.get(p) == Some(&b'{') {
                    out.push((node, quote));
                }
            }
            continue;
        }
        super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter());
        });
    }
    out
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
    if runs.is_empty() {
        return false;
    }
    let saved = SavedGroup::new(w, group);
    bulk.clone().restore(w, losses, group);
    for (node, at) in runs {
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

/// The openers whose kinds the kind rescue escapes.
#[derive(Clone)]
pub(super) struct KindsReported<'t>(Vec<(N<'t>, usize)>);

impl<'t> KindsReported<'t> {
    /// The bare openers `reported`, the constructs of the failed verify and fallback parses, and the line openers
    /// of all three, which carve-rs keeps out of the constructs. As in carve-js the rescue gives them no line kind.
    pub(super) fn new(parses: [&Check<'t>; 3], reported: &[(N<'t>, usize)]) -> Self {
        let [_, verified, fallback] = parses;
        let lines = parses.into_iter().flat_map(|check| {
            check
                .escapes
                .iter()
                .filter(|(node, at)| check.line_escapes.contains(&(id(*node), *at)))
        });
        Self(
            reported
                .iter()
                .chain(&verified.constructs)
                .chain(&fallback.constructs)
                .chain(lines)
                .copied()
                .collect(),
        )
    }
}

/// A kind rescue that waits for the authored-block fallback of its group (carve#7879).
#[derive(Clone)]
pub(in crate::write) struct DeferredKindRescue<'t> {
    host: usize,
    bulk: SavedGroup<'t>,
    kinds: KindsReported<'t>,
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
    kinds: KindsReported<'t>,
) -> bool {
    if w.authored.is_none() {
        return kind_rescue(w, (doc, group, first), round, bulk, &kinds) != KindRescue::Failed;
    }
    if let Some(host) = group.first().filter(|_| !kinds.0.is_empty()) {
        w.deferred_kind_rescue = Some(DeferredKindRescue {
            host: id(host),
            bulk,
            kinds,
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
    };
    kind_rescue(
        w,
        (doc, group, first),
        &mut round,
        rescue.bulk,
        &rescue.kinds,
    ) == KindRescue::Kept
}

/// C2-W-088: the bulk candidate plus every potential opener of every kind the bare, verify or fallback parse
/// reported, verified once.
fn kind_rescue<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
    bulk: SavedGroup<'t>,
    kinds: &KindsReported<'t>,
) -> KindRescue {
    if kinds.0.is_empty() {
        return KindRescue::Failed;
    }
    let losses = w.sp.losses.len();
    let saved = SavedGroup::new(w, group);
    bulk.restore(w, losses, group);
    let mut check = Check::seeded(&kinds.0);
    escape_kinds(w, &mut check, group);
    for (node, at) in &check.escapes {
        w.add_escape(*node, *at);
    }
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return KindRescue::Refused;
    }
    let _ = compare_group(w, doc, group, first, round);
    if round.equal {
        return KindRescue::Kept;
    }
    saved.restore(w, losses, group);
    KindRescue::Failed
}
