//! C2-W-088: the plain fallback, the last step of a group. It starts from the reported-openers-only candidate and
//! escapes every ASCII punctuation character of each leaf block, title and caption that does not read back.

use super::super::check::Check;
use super::super::node::{self, N, children, for_each_slot, id, kind, text};
use super::super::repair::SavedGroup;
use super::super::state::Writer;
use super::super::{GroupReads, Round, blocks, compare_group, reset_lines};
use super::cell_backticks::paired_backticks;
use super::lone_blocks::{Reading, failing_texts};
use super::{may_parse, texts_inside};
use crate::ast::NodeKind;
use crate::view::Arr;
use std::collections::HashSet;
use std::ops::ControlFlow;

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

    /// A failed fallback leaves the group as it was. `take_nearest` can still take its spelling.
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
        let steps = Steps {
            at,
            line_ends: w.lines.iter().any(|line| line.contains('\r')),
            escaped: HashSet::new(),
        };
        let kept = match steps.run(w, round, &self.forms, &self.earlier) {
            ControlFlow::Break(outcome) => outcome,
            ControlFlow::Continue(()) => Outcome::Failed,
        };
        if kept == Outcome::Failed {
            saved.restore(w, losses, group);
            (round.last, round.source) = last;
        }
        kept
    }
}

/// Continues where the group does not read back yet.
type Step<T = ()> = ControlFlow<Outcome, T>;

/// The steps of the plain fallback. Each adds escapes or forms to the one before and is tried where it adds any.
struct Steps<'t> {
    at: (N<'t>, Arr<'t>, bool),
    line_ends: bool,
    /// The texts whose punctuation is escaped.
    escaped: HashSet<usize>,
}

impl<'t> Steps<'t> {
    fn run(
        mut self,
        w: &mut Writer<'t>,
        round: &mut Round<'_>,
        forms: &[N<'t>],
        earlier: &[N<'t>],
    ) -> Step {
        let group = self.at.1;
        let failing = self.escape_references(w, round, forms)?;
        let is_changed = self.escape(w, failing) || !forms.is_empty();
        self.attempt(w, round, is_changed)?;
        // What still fails does so through a cell beside it.
        let mut failing = self.failing(w, round, false)?;
        let paired = paired_runs(w, group, &failing);
        if !paired.is_empty() {
            for (node, at) in paired {
                w.add_escape(node, at);
            }
            self.attempt(w, round, true)?;
            failing = self.failing(w, round, false)?;
        }
        let is_changed = self.escape(w, failing);
        self.attempt(w, round, is_changed)?;
        // The bulk candidate asked for its forms beside marks that are escaped now, so they come late.
        let asked: HashSet<_> = forms.iter().map(|node| id(*node)).collect();
        add_forms(w, earlier);
        let is_changed = earlier.iter().any(|node| !asked.contains(&id(*node)));
        self.attempt(w, round, is_changed)?;
        w.waiting.nearest = Some(SavedGroup::new(w, group));
        let mut every = Vec::new();
        texts_below(group, &mut every);
        let is_changed = self.escape(w, every);
        self.attempt(w, round, is_changed)
    }

    /// The texts of references come first: where they are the cause, a second format takes the reference verbatim and
    /// would write the text around it bare. Returns the texts that fail then.
    fn escape_references(
        &mut self,
        w: &mut Writer<'t>,
        round: &mut Round<'_>,
        forms: &[N<'t>],
    ) -> Step<Vec<N<'t>>> {
        let failing = self.failing(w, round, true)?;
        add_forms(w, forms);
        let inside = reference_texts(self.at.1);
        let mut references = failing.clone();
        references.retain(|node| inside.contains(&id(*node)));
        if references.is_empty() || references.len() == failing.len() {
            return ControlFlow::Continue(failing);
        }
        self.escape(w, references);
        self.attempt(w, round, true)?;
        // A block that its reference alone made fail reads back now and keeps the text around it.
        self.failing(w, round, true)
    }

    fn failing(&self, w: &mut Writer<'t>, round: &Round<'_>, cells: bool) -> Step<Vec<N<'t>>> {
        let (_, group, first) = self.at;
        let how = Reading {
            first,
            line_ends: self.line_ends,
            cells,
        };
        match failing_texts(w, group, how, round) {
            Some(texts) => ControlFlow::Continue(texts),
            None => ControlFlow::Break(Outcome::Refused),
        }
    }

    /// Escapes every ASCII punctuation character of `texts`; false where all of them had that before.
    fn escape(&mut self, w: &mut Writer<'t>, texts: Vec<N<'t>>) -> bool {
        let count = self.escaped.len();
        for node in texts {
            if self.escaped.insert(id(node)) {
                w.add_escapes(node, punctuation(text(node)));
            }
        }
        self.escaped.len() > count
    }

    fn attempt(&self, w: &mut Writer<'t>, round: &mut Round<'_>, is_changed: bool) -> Step {
        if !is_changed {
            return ControlFlow::Continue(());
        }
        match read_back(w, self.at, round) {
            Outcome::Failed => ControlFlow::Continue(()),
            settled => ControlFlow::Break(settled),
        }
    }
}

/// In the rows that hold one of `texts`: the backticks that pair with a later run of their line.
fn paired_runs<'t>(w: &Writer<'t>, group: Arr<'t>, texts: &[N<'t>]) -> Vec<(N<'t>, usize)> {
    let failing: HashSet<_> = texts.iter().map(|node| id(*node)).collect();
    let mut below = Vec::new();
    for node in group {
        below.push(node);
        node::descendants(node, &mut below);
    }
    below.retain(|node| {
        let mut texts = Vec::new();
        if kind(*node) == NodeKind::TableRow {
            texts_below(children(*node), &mut texts);
        }
        texts.iter().any(|text| failing.contains(&id(*text)))
    });
    below
        .into_iter()
        .flat_map(|row| paired_backticks(w, row))
        .collect()
}

fn add_forms(w: &mut Writer<'_>, nodes: &[N<'_>]) {
    for node in nodes {
        w.add_form(id(*node));
    }
}

pub(super) fn read_back<'t>(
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
