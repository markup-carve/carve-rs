//! C2-W-088: the second start of a group whose repairs failed behind an escaped definition opener.

use super::super::check::Check;
use super::super::node::{N, id};
use super::super::repair::SavedGroup;
use super::StageB;

/// The bare state of a group, and the openers inside a first inline node its parse read as definitions.
pub(super) struct Restart<'t> {
    bare: SavedGroup<'t>,
    /// The losses reported when it was saved, which stay.
    losses: usize,
    first: bool,
    openers: Vec<(N<'t>, usize)>,
}

impl<'t> StageB<'_, 't, '_> {
    /// Keeps the bare state when `bare` escapes such an opener. A group restarts at most once.
    pub(super) fn keep_restart(&mut self, bare: &Check<'t>) {
        // With an authored source the fallback of C2-W-088 on it comes next.
        if self.restarted || self.w.authored.is_some() {
            return;
        }
        let openers: Vec<_> = bare
            .escapes
            .iter()
            .copied()
            .filter(|(node, at)| {
                let key = (id(*node), *at);
                bare.line_escapes.contains(&key) && bare.own_escapes.contains(&key)
            })
            .collect();
        if !openers.is_empty() {
            self.restart = Some(Restart {
                bare: SavedGroup::new(self.w, self.group),
                losses: self.w.sp.losses.len(),
                first: self.first,
                openers,
            });
        }
    }

    /// The bare parse of a definition hides the rest of its line, so the repairs there came one round late. The
    /// procedure runs again with the openers escaped from the start. False where nothing was kept.
    pub(super) fn restart_behind_definitions(&mut self) -> bool {
        let Some(Restart {
            bare,
            losses,
            first,
            openers,
        }) = self.restart.take()
        else {
            return false;
        };
        self.restarted = true;
        bare.restore(self.w, losses, self.group);
        self.first = first;
        for (node, at) in openers {
            self.w.add_escape(node, at);
        }
        self.write();
        self.rounds(losses);
        true
    }
}
