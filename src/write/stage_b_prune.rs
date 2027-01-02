//! Remove fallback dollar and caret escapes that no longer change its readback tree.

use super::super::check::{Check, Chunk};
use super::super::node::{N, id, kind, text};
use super::super::{SavedGroup, group_source};
use super::StageB;
use crate::ast::NodeKind;
use crate::write::grammar::byte;

/// C2-W-133: each pruned caret takes a parse, so their number does not grow with the group.
const MAX_CARETS: usize = 4;

impl<'t> StageB<'_, 't, '_> {
    pub(super) fn prune_dollar_escapes(&mut self) {
        let candidates = self.dollar_escapes();
        self.prune(candidates);
    }

    /// The verify parse can report a caret that only read on because an opener behind it stood bare. Its backslash goes
    /// again where the group, with both escaped, reads the same without it (C2-W-088). Only a text `^[` reads on that
    /// far.
    pub(super) fn prune_verified_carets(&mut self, reported: &[(N<'t>, usize)]) {
        if !reported.iter().any(|(node, _)| text(node).contains("^[")) {
            return;
        }
        let carets = reported.iter().copied().filter(|&(node, at)| {
            text(node).get(at..) == Some("^") && self.w.escapes_of(node).contains(&at)
        });
        let candidates = carets.take(MAX_CARETS).collect();
        self.prune(candidates);
    }

    /// A trial that no C2-W-125 row asked for goes again where the group reads the same without it, as the write of an
    /// authored block never adds it (C2-W-166). All go in one step, so their number costs no parse.
    pub(super) fn prune_rowless_trials(&mut self, verified: &Check<'t>) {
        if self.w.authored.is_some() || verified.rowless_trials.is_empty() {
            return;
        }
        let trials = verified.escapes.iter().filter(|(node, at)| {
            verified.rowless_trials.contains(&(id(*node), *at))
                && self.w.escapes_of(*node).contains(at)
        });
        let trials: Vec<_> = trials.copied().collect();
        if trials.is_empty() {
            return;
        }
        let source = group_source(self.w, self.first);
        if !self.can_charge(source.len().saturating_mul(2)) {
            return;
        }
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        for (node, at) in trials {
            if let Some(escapes) = self.w.sp.escapes.get_mut(&id(node)) {
                escapes.retain(|&offset| offset != at);
            }
        }
        self.write();
        let original = Chunk::new(source);
        let trial = Chunk::new(group_source(self.w, self.first));
        let same = super::super::node::trees_equal(original.parse(self.w), trial.parse(self.w));
        if !same || self.w.sp.losses.len() != losses {
            saved.restore(self.w, losses, self.group);
        }
    }

    fn prune(&mut self, candidates: Vec<(N<'t>, usize)>) {
        if candidates.is_empty() {
            return;
        }
        let mut source = group_source(self.w, self.first);
        if !self.can_charge(source.len()) {
            return;
        }
        let original = Chunk::new(source.clone());
        let original_tree = original.parse(self.w);
        for (node, at) in candidates {
            if !self.can_charge(source.len()) {
                break;
            }
            let saved = SavedGroup::new(self.w, self.group);
            let losses = self.w.sp.losses.len();
            if let Some(escapes) = self.w.sp.escapes.get_mut(&id(node)) {
                escapes.retain(|&offset| offset != at);
            }
            self.write();
            let trial = group_source(self.w, self.first);
            if !self.can_charge(trial.len()) {
                saved.restore(self.w, losses, self.group);
                break;
            }
            let parsed = Chunk::new(trial.clone());
            let same = super::super::node::trees_equal(original_tree, parsed.parse(self.w));
            if same && self.w.sp.losses.len() == losses {
                source = trial;
            } else {
                saved.restore(self.w, losses, self.group);
            }
        }
    }

    fn can_charge(&self, chars: usize) -> bool {
        self.w.work_chars.saturating_add(chars) <= self.w.work_limit
            && self.w.work_chars.saturating_add(chars) <= self.w.work_cap
    }

    fn dollar_escapes(&self) -> Vec<(N<'t>, usize)> {
        let mut found = Vec::new();
        let mut pending: Vec<_> = self.group.iter().collect();
        while let Some(node) = pending.pop() {
            if kind(node) == NodeKind::Text {
                found.extend(
                    self.w
                        .escapes_of(node)
                        .iter()
                        .copied()
                        .filter(|&at| text(node).as_bytes().get(at) == Some(&byte::MATH))
                        .map(|at| (node, at)),
                );
            }
            super::super::node::for_each_slot(node, false, &mut |slot, _, _| {
                pending.extend(slot.iter());
            });
        }
        found
    }
}
