//! C2-W-088: the plain fallback, the last step of a group. It starts from the reported-openers-only candidate and
//! escapes every ASCII punctuation character of each leaf block, title and caption that does not read back.

use super::super::check::Check;
use super::super::node::{self, N, for_each_slot, id, kind, text};
use super::super::repair::SavedGroup;
use super::super::state::Writer;
use super::super::{GroupReads, Round, blocks, compare_group, reset_lines};
use super::lone_blocks::failing_texts;
use super::{may_parse, texts_inside};
use crate::ast::NodeKind;
use crate::view::Arr;
use std::collections::HashSet;

/// What the plain fallback of a group starts from. With an authored source it waits until the authored-block fallback
/// has failed, so a form that reads back through its source keeps those bytes.
#[derive(Clone)]
pub(in crate::write) struct PlainFallback<'t> {
    host: usize,
    /// The reported-openers-only candidate, whose repairs stay where they read back.
    candidate: SavedGroup<'t>,
    /// The braced forms (C2-W-069, C2-W-070) the parse of the candidate asked for, and those of the bulk candidate.
    forms: Vec<N<'t>>,
    earlier: Vec<N<'t>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Kept,
    Refused,
    Failed,
}

impl<'t> PlainFallback<'t> {
    /// Reads the group as `w` holds it, the candidate whose parse is `failed`; `bulk` is the parse of the bulk one.
    pub(super) fn new(
        w: &Writer<'t>,
        group: Arr<'t>,
        failed: &Check<'t>,
        bulk: &Check<'t>,
    ) -> Option<Self> {
        Some(Self {
            host: id(group.first()?),
            candidate: SavedGroup::new(w, group),
            forms: failed.forms.clone(),
            earlier: bulk.forms.clone(),
        })
    }

    /// The fallback that waited for the authored source. True where the group reads back; the caller takes the
    /// reported losses back.
    pub(in crate::write) fn settle(
        self,
        w: &mut Writer<'t>,
        (doc, group, first): (N<'t>, Arr<'t>, bool),
        reads: GroupReads<'_>,
    ) -> bool {
        if group.first().map(id) != Some(self.host) {
            return false;
        }
        self.run(w, (doc, group, first), &mut reads.round()) == Outcome::Kept
    }

    /// Every ASCII punctuation character of the blocks that fail. The texts of references come first: where they are
    /// the cause, a second format takes the reference verbatim and would write the text around it bare. A failed
    /// fallback leaves the group as it was.
    pub(super) fn run(
        self,
        w: &mut Writer<'t>,
        at: (N<'t>, Arr<'t>, bool),
        round: &mut Round<'_>,
    ) -> Outcome {
        let group = at.1;
        let losses = w.sp.losses.len();
        let saved = SavedGroup::new(w, group);
        let last = (round.last, round.source);
        self.candidate.restore(w, losses, group);
        let kept = Self::attempts(w, at, round, (self.forms, self.earlier));
        if kept == Outcome::Failed {
            saved.restore(w, losses, group);
            (round.last, round.source) = last;
        }
        kept
    }

    fn attempts(
        w: &mut Writer<'t>,
        at: (N<'t>, Arr<'t>, bool),
        round: &mut Round<'_>,
        (forms, earlier): (Vec<N<'t>>, Vec<N<'t>>),
    ) -> Outcome {
        let (_, group, first) = at;
        let line_ends = w.lines.iter().any(|line| line.contains('\r'));
        let Some(mut failing) = failing_texts(w, (group, first), line_ends, round) else {
            return Outcome::Refused;
        };
        // The bulk candidate asked for its forms beside marks that are escaped now, so they come second.
        let asked: HashSet<_> = forms.iter().map(|node| id(*node)).collect();
        let more = earlier.iter().any(|node| !asked.contains(&id(*node)));
        add_forms(w, forms);
        let inside = reference_texts(group);
        let mut references = failing.clone();
        references.retain(|node| inside.contains(&id(*node)));
        if !references.is_empty() && references.len() < failing.len() {
            escape_punctuation(w, references);
            let kept = read_back(w, at, round);
            if kept != Outcome::Failed {
                return kept;
            }
            // A block that its reference alone made fail reads back now and keeps the text around it.
            let Some(still) = failing_texts(w, (group, first), line_ends, round) else {
                return Outcome::Refused;
            };
            failing = still;
        }
        let count = failing.len();
        escape_punctuation(w, failing);
        let mut kept = read_back(w, at, round);
        if kept == Outcome::Failed && more {
            add_forms(w, earlier);
            kept = read_back(w, at, round);
        }
        // Two table cells that read back alone can still pair with each other, so no text may stay bare here.
        let mut every = Vec::new();
        texts_below(group, &mut every);
        if kept == Outcome::Failed && count < every.len() {
            escape_punctuation(w, every);
            kept = read_back(w, at, round);
        }
        kept
    }
}

fn add_forms<'t>(w: &mut Writer<'t>, nodes: Vec<N<'t>>) {
    for node in nodes {
        w.add_form(id(node));
    }
}

fn read_back<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    round: &mut Round<'_>,
) -> Outcome {
    reset_lines(w);
    blocks::write_blocks(w, group, "", 0, false);
    if !may_parse(w, group, first) {
        return Outcome::Refused;
    }
    compare_group(w, doc, group, first, round);
    if round.equal {
        Outcome::Kept
    } else {
        Outcome::Failed
    }
}

/// The texts inside the references of the group, which the next write reads from the sidecar (C2-W-075).
fn reference_texts(group: Arr<'_>) -> HashSet<usize> {
    texts_inside(group, |node| {
        matches!(kind(node), NodeKind::Link | NodeKind::Image) && node::has(node, "key")
    })
}

fn escape_punctuation<'t>(w: &mut Writer<'t>, texts: Vec<N<'t>>) {
    for node in texts {
        w.add_escapes(node, punctuation(text(node)));
    }
}

fn punctuation(value: &str) -> impl Iterator<Item = usize> {
    value
        .bytes()
        .enumerate()
        .filter(|(_, byte)| byte.is_ascii_punctuation())
        .map(|(at, _)| at)
}

pub(super) fn texts_below<'t>(nodes: Arr<'t>, texts: &mut Vec<N<'t>>) {
    let mut pending: Vec<_> = nodes.iter().collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Text {
            texts.push(node);
        } else {
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
    }
}
