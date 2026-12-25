//! C2-W-088: the note repair of a group, which waits for its authored-block fallback.

use super::super::node::{N, id};
use super::super::repair::SavedGroup;
use super::super::state::Writer;
use super::super::{GroupReads, Round};
use super::StageB;
use crate::view::Arr;

/// What the late note repair of a group starts from.
#[derive(Clone)]
pub(in crate::write) struct LateNote<'t> {
    host: usize,
    /// The group before any repair.
    bare: SavedGroup<'t>,
    /// The group as the failed fallback left it.
    failed: SavedGroup<'t>,
}

impl<'t> StageB<'_, 't, '_> {
    /// With an authored source the group keeps its own bytes where they read back, so its note repair waits. True
    /// where it settles the group here.
    pub(super) fn note_now_or_later(&mut self, bare: &SavedGroup<'t>) -> bool {
        if self.w.authored.is_none() {
            return self.settle_pending_note(bare)
                || self.restart_behind_definitions()
                || self.escape_caret_links();
        }
        self.w.waiting.late = self.group.first().map(|host| LateNote {
            host: id(host),
            bare: bare.clone(),
            failed: SavedGroup::new(self.w, self.group),
        });
        false
    }
}

/// The note repair of a group whose authored-block fallback did not read back either. True where it reads back; the
/// caller takes the losses of the group back.
pub(in crate::write) fn late_note<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reads: GroupReads<'_>,
    note: LateNote<'t>,
) -> bool {
    if group.first().map(id) != Some(note.host) {
        return false;
    }
    let losses = w.sp.losses.len();
    let settled = SavedGroup::new(w, group);
    note.failed.restore(w, losses, group);
    let round = Round {
        chunks: reads.kept,
        reads: reads.reads,
        last: None,
        try_authored: false,
        source: None,
        equal: false,
        repeated: false,
    };
    let mut stage = StageB {
        reported: losses,
        w,
        doc,
        group,
        first,
        round,
        restart: None,
        restarted: false,
        context_blank: false,
    };
    let kept = stage.settle_pending_note(&note.bare) && stage.round.equal;
    if !kept {
        // A refused parse is a reported loss of the group (C2-W-133), also where the earlier spelling stays.
        let refused: Vec<_> = (w.sp.losses.drain(losses..))
            .filter(|loss| loss.code == "writer-refused")
            .collect();
        settled.restore(w, losses, group);
        w.sp.losses.extend(refused);
    }
    kept
}
