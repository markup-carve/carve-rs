//! Remove fallback dollar escapes that no longer change its readback tree.

use super::super::check::Chunk;
use super::super::node::{N, id, kind, text};
use super::super::{SavedGroup, group_source};
use super::StageB;
use crate::ast::NodeKind;
use crate::write::grammar::byte;

impl<'t> StageB<'_, 't, '_> {
    pub(super) fn prune_dollar_escapes(&mut self) {
        let candidates = self.dollar_escapes();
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
