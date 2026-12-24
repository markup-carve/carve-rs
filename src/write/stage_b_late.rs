//! C2-W-088: the rescues of a group beyond the fixed steps, which wait for its authored-block fallback.

use super::super::node::{N, id};
use super::super::repair::SavedGroup;
use super::super::state::Writer;
use super::super::{GroupReads, Round};
use super::StageB;
use crate::view::Arr;

/// What the late rescues of a group start from.
#[derive(Clone)]
pub(in crate::write) struct LateRescue<'t> {
    host: usize,
    /// The group before any repair.
    bare: SavedGroup<'t>,
    /// The group as the failed fallback left it, and the escapes its parse asked for.
    failed: SavedGroup<'t>,
    asked: Vec<(N<'t>, usize)>,
}

impl<'t> StageB<'_, 't, '_> {
    /// With an authored source the group keeps its own bytes where they read back, so its rescues wait. True where
    /// one settles the group here.
    pub(super) fn rescue_now_or_later(
        &mut self,
        bare: &SavedGroup<'t>,
        asked: &[(N<'t>, usize)],
    ) -> bool {
        if self.w.authored.is_none() {
            return self.pair_rescue(asked)
                || self.settle_pending_note(bare)
                || self.restart_behind_definitions()
                || self.escape_caret_links();
        }
        self.w.waiting.late = self.group.first().map(|host| LateRescue {
            host: id(host),
            bare: bare.clone(),
            failed: SavedGroup::new(self.w, self.group),
            asked: asked.to_vec(),
        });
        false
    }
}

/// The rescues of a group whose authored-block fallback did not read back either. True where one reads back; the
/// caller takes the losses of the group back.
pub(in crate::write) fn late_rescue<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reads: GroupReads<'_>,
    rescue: LateRescue<'t>,
) -> bool {
    if group.first().map(id) != Some(rescue.host) {
        return false;
    }
    let losses = w.sp.losses.len();
    let settled = SavedGroup::new(w, group);
    rescue.failed.restore(w, losses, group);
    let round = Round {
        chunks: reads.kept,
        reads: reads.reads,
        last: None,
        try_authored: false,
        source: None,
        equal: false,
        rescue: false,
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
    let kept = (stage.pair_rescue(&rescue.asked) || stage.settle_pending_note(&rescue.bare))
        && stage.round.equal;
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
