//! The last candidate for a text `^[` that has to stay pending before a collapsed caret label (C2-I-089).

use super::super::check::Check;
use super::super::node::{N, children, for_each_slot, id, text};
use super::super::{SavedGroup, state::Writer};
use super::{StageB, collapsed_reference_texts};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;
use std::collections::HashSet;

/// Rounds that can each expose one more opener of the text before the label.
const MAX_ROUNDS: usize = 4;

impl<'t> StageB<'_, 't, '_> {
    /// C2-I-089, C2-W-125 case eight: a collapsed caret label forms only while the text note before it stays pending,
    /// so the note keeps its bare `^[`. The other openers the parses report take the backslash, and so does each `]`
    /// that would then close the note. `bare` is the group before any repair. True where the group is settled.
    pub(super) fn settle_pending_note(&mut self, bare: &SavedGroup<'t>) -> bool {
        let labels = caret_labels(self.group);
        if labels.is_empty() {
            return false;
        }
        let failed = SavedGroup::new(self.w, self.group);
        let parsed = (self.round.last, self.round.source);
        let losses = self.w.sp.losses.len();
        let label_ids: HashSet<_> = labels.iter().map(|n| id(*n)).collect();
        let beside = label_block_nodes(self.group, &label_ids);
        if self.settle_note_rounds(MAX_ROUNDS) {
            return true;
        }
        let start = (bare, losses);
        let mut asked = Vec::new();
        // A refused parse is the reported loss of the group (C2-W-133), so no later candidate replaces it.
        if self.try_note(start, &asked, &label_ids, false).is_none() || self.round.equal {
            return true;
        }
        // With its caret escaped the label reads as text of the note, so this parse reports the openers before it.
        bare.clone().restore(self.w, losses, self.group);
        for &label in &labels {
            self.w.add_escape(label, 0);
        }
        let mut found = self.read_candidate();
        for _ in 0..MAX_ROUNDS {
            let Some(check) = &found else { return true };
            if !add_note_openers(self.w, check, (&label_ids, &beside), &mut asked) {
                break;
            }
            found = self.try_note(start, &asked, &label_ids, false);
            if self.round.equal {
                return true;
            }
        }
        // A label behind the note can also need the closer of a bracket pair of its text escaped.
        if found.is_none()
            || self.try_note(start, &asked, &label_ids, true).is_none()
            || self.round.equal
        {
            return true;
        }
        failed.restore(self.w, losses, self.group);
        (self.round.last, self.round.source) = parsed;
        false
    }

    /// C2-W-125 case five: the last candidate with the leading caret of each lost link escaped, for a group whose
    /// escaped note no longer keeps the caret pair ordinary. True where the group is settled.
    pub(super) fn escape_caret_links(&mut self) -> bool {
        // With an authored source the fallback of C2-W-088 on it comes next.
        if self.w.authored.is_some() {
            return false;
        }
        if self
            .group
            .iter()
            .all(|node| caret_link_nodes(node).is_empty())
        {
            return false;
        }
        let failed = SavedGroup::new(self.w, self.group);
        let parsed = (self.round.last, self.round.source);
        let losses = self.w.sp.losses.len();
        let mut escaped = false;
        for _ in 0..=MAX_ROUNDS {
            // As in `settle_pending_note`, a refused parse is the reported loss of the group.
            let Some(check) = self.read_candidate() else {
                return true;
            };
            if self.round.equal {
                return true;
            }
            let mut asked = caret_links(self.w, self.group, &check);
            // A restored link can leave an earlier bracket open, which the next parse then reports.
            if escaped {
                asked.extend(check.escapes);
            }
            asked.retain(|&(node, at)| self.w.escapes_of(node).binary_search(&at).is_err());
            if asked.is_empty() {
                break;
            }
            escaped = true;
            for (node, at) in asked {
                self.w.add_escape(node, at);
            }
        }
        self.round.equal = false;
        failed.restore(self.w, losses, self.group);
        (self.round.last, self.round.source) = parsed;
        false
    }

    /// The bare group with the openers `asked`, and the closers that then end the note, or `every` one behind it.
    fn try_note(
        &mut self,
        (bare, losses): (&SavedGroup<'t>, usize),
        asked: &[(N<'t>, usize)],
        labels: &HashSet<usize>,
        every: bool,
    ) -> Option<Check<'t>> {
        bare.clone().restore(self.w, losses, self.group);
        for &(node, at) in asked {
            self.w.add_escape(node, at);
        }
        for (node, at) in pending_note_closers(self.w, self.group, labels, every) {
            self.w.add_escape(node, at);
        }
        self.read_candidate()
    }

    pub(super) fn read_candidate(&mut self) -> Option<Check<'t>> {
        self.write();
        self.may_parse().then(|| self.compare())
    }
}

/// The texts of the group's collapsed labels that start with a caret.
fn caret_labels(group: Arr<'_>) -> Vec<N<'_>> {
    let labels = collapsed_reference_texts(group);
    let mut found = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if labels.contains(&id(node)) && text(node).starts_with(ch::CARET) {
            found.push(node);
        }
        for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    found
}

/// C2-W-125 case eight: behind the escaped closers of a note a collapsed label that is a lone caret forms as it is,
/// and a backslash would change its key.
pub(super) fn keep_label_carets(group: Arr<'_>, check: &mut Check<'_>) {
    let lone: HashSet<_> = caret_labels(group)
        .into_iter()
        .filter(|label| text(*label).len() == ch::CARET.len_utf8())
        .map(id)
        .collect();
    check.drop_escapes_if(|node, at| at == 0 && lone.contains(&id(node)));
}

/// The bare carets of the links `check` misses. A leaf block it finds wrong only elsewhere gives all of its links.
fn caret_links<'t>(w: &Writer<'_>, group: Arr<'t>, check: &Check<'t>) -> Vec<(N<'t>, usize)> {
    let lost: HashSet<_> = check.losses.iter().map(|(node, _)| id(*node)).collect();
    let mut wrong = lost.clone();
    wrong.extend(check.escapes.iter().map(|(node, _)| id(*node)));
    let mut found = Vec::new();
    let mut leaves: Vec<_> = group.iter().collect();
    while let Some(leaf) = leaves.pop() {
        if !super::super::node::is_inline_parent(leaf) {
            for_each_slot(leaf, false, &mut |slot, _, _| leaves.extend(slot.iter()));
            continue;
        }
        let mut links = caret_link_nodes(leaf);
        links.retain(|(_, first)| w.escapes_of(*first).first() != Some(&0));
        let missed = links.iter().any(|(link, _)| lost.contains(&id(*link)));
        if missed || holds_any(leaf, &wrong) {
            let asked = links
                .into_iter()
                .filter(|(link, _)| !missed || lost.contains(&id(*link)));
            found.extend(asked.map(|(_, first)| (first, 0)));
        }
    }
    found
}

fn holds_any(node: N<'_>, ids: &HashSet<usize>) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if ids.contains(&id(node)) {
            return true;
        }
        for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    false
}

/// The links below `node` whose text starts with a caret, each with that text. In an inline note the caret is ordinary
/// (C2-I-089), and in a collapsed label a backslash changes the key.
fn caret_link_nodes(node: N<'_>) -> Vec<(N<'_>, N<'_>)> {
    let mut found = Vec::new();
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Link
            && !grammar::content_label(node)
            && let Some(first) = children(node).first()
            && kind(first) == NodeKind::Text
            && text(first).starts_with(ch::CARET)
        {
            found.push((node, first));
        }
        if kind(node) != NodeKind::InlineFootnote {
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
    }
    found
}

/// The nodes of the leaf blocks that hold one of `labels`.
fn label_block_nodes(group: Arr<'_>, labels: &HashSet<usize>) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut leaves: Vec<_> = group.iter().collect();
    while let Some(leaf) = leaves.pop() {
        if !super::super::node::is_inline_parent(leaf) {
            for_each_slot(leaf, false, &mut |slot, _, _| leaves.extend(slot.iter()));
            continue;
        }
        let mut below = Vec::new();
        let mut pending = vec![leaf];
        while let Some(node) = pending.pop() {
            below.push(id(node));
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
        if below.iter().any(|node| labels.contains(node)) {
            found.extend(below);
        }
    }
    found
}

/// Adds the openers `check` asks for to `asked`, without the label's own and the bracket of a `^[` in a block
/// `beside` a label: only that note stays pending for the label.
fn add_note_openers<'t>(
    w: &Writer<'_>,
    check: &Check<'t>,
    (labels, beside): (&HashSet<usize>, &HashSet<usize>),
    asked: &mut Vec<(N<'t>, usize)>,
) -> bool {
    let before = asked.len();
    for &(node, at) in &check.escapes {
        let opens_note = text(node)
            .get(..=at)
            .is_some_and(|t| t.ends_with(grammar::INLINE_NOTE));
        let pending = opens_note && beside.contains(&id(node));
        if !(labels.contains(&id(node)) || pending)
            && w.escapes_of(node).binary_search(&at).is_err()
        {
            asked.push((node, at));
        }
    }
    asked.len() > before
}

/// Each bare `]` before a label that closes the pending text note around it, or `every` one in that note.
fn pending_note_closers<'t>(
    w: &Writer<'_>,
    group: Arr<'t>,
    labels: &HashSet<usize>,
    every: bool,
) -> Vec<(N<'t>, usize)> {
    let mut found = Vec::new();
    let mut leaves: Vec<_> = group.iter().collect();
    while let Some(leaf) = leaves.pop() {
        if super::super::node::is_inline_parent(leaf) {
            let scan = NoteScan {
                every,
                ..NoteScan::default()
            };
            scan.run(w, children(leaf), labels, &mut found);
        } else {
            for_each_slot(leaf, false, &mut |slot, _, _| leaves.extend(slot.iter()));
        }
    }
    found
}

/// The brackets open since a bare `^[`, and the closers seen at its own depth.
#[derive(Default)]
struct NoteScan<'t> {
    /// Whether the closer of a pair inside the note counts too.
    every: bool,
    depth: usize,
    closers: Vec<(N<'t>, usize)>,
}

impl<'t> NoteScan<'t> {
    fn run(
        mut self,
        w: &Writer<'_>,
        nodes: Arr<'t>,
        labels: &HashSet<usize>,
        found: &mut Vec<(N<'t>, usize)>,
    ) {
        let mut pending: Vec<_> = nodes.iter().collect();
        pending.reverse();
        while let Some(node) = pending.pop() {
            match kind(node) {
                NodeKind::Text => self.text(w, node),
                NodeKind::Link | NodeKind::Image => {
                    if children(node)
                        .first()
                        .is_some_and(|n| labels.contains(&id(n)))
                    {
                        found.append(&mut self.closers);
                        self.depth = 0;
                    }
                }
                NodeKind::Emphasis | NodeKind::Strong => {
                    pending.extend(children(node).iter().collect::<Vec<_>>().into_iter().rev());
                }
                _ => {}
            }
        }
    }

    fn text(&mut self, w: &Writer<'_>, node: N<'t>) {
        let value = text(node).as_bytes();
        let escapes = w.escapes_of(node);
        for (at, &b) in value.iter().enumerate() {
            if escapes.binary_search(&at).is_ok() {
                continue;
            }
            match b {
                byte::LBRACKET if self.depth > 0 => self.depth += 1,
                byte::LBRACKET
                    if at.checked_sub(1).and_then(|k| value.get(k)) == Some(&byte::CARET) =>
                {
                    self.depth = 1;
                }
                byte::RBRACKET if self.depth == 1 || (self.every && self.depth > 1) => {
                    self.closers.push((node, at));
                }
                byte::RBRACKET if self.depth > 1 => self.depth -= 1,
                _ => {}
            }
        }
    }
}
