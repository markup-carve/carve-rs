//! C2-W-005, C2-W-097: the alt text of an image behind an open `^[`, which can read otherwise than on its own.

use super::super::SavedGroup;
use super::super::node::text;
use super::StageB;
use crate::hash::AddrSet;
use crate::write::grammar;
use crate::write::inline::OtherAlt;

/// C2-W-133: each turn writes and reads the whole group, so their number does not grow with the group.
const ALT_TURNS: usize = 4;

impl StageB<'_, '_, '_> {
    /// An image takes another spelling of its alt text only where the earlier ones do not read back in the document. The
    /// write tested them without the open note in front, so a settled group tries again the one that can.
    pub(super) fn place_alts(&mut self) {
        // Each write of the group adds its images in document order.
        let mut seen = AddrSet::default();
        let mut alts = std::mem::take(&mut self.w.notes.other_alts);
        alts.retain(|alt| seen.insert(alt.image));
        if alts.is_empty() || self.w.sp.losses.len() > self.reported {
            return;
        }
        if !self.holds_text_note() {
            alts.retain(|alt| alt.noted);
        }
        if alts.is_empty() || self.write_alts(&alts) || alts.len() == 1 {
            return;
        }
        for alt in alts.iter().take(ALT_TURNS) {
            self.write_alts(&[*alt]);
        }
    }

    fn holds_text_note(&self) -> bool {
        self.texts()
            .iter()
            .any(|node| text(*node).contains(grammar::INLINE_NOTE))
    }

    fn write_alts(&mut self, alts: &[OtherAlt]) -> bool {
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        let placed = alts.iter().map(|alt| (alt.image, alt.form));
        self.w.notes.placed_alts.extend(placed);
        let first = self.first;
        self.first &= !self.w.blank_first;
        self.write();
        let equal = self.reads_back(losses);
        self.first = first;
        if !equal {
            for alt in alts {
                self.w.notes.placed_alts.remove(&alt.image);
            }
            saved.restore(self.w, losses, self.group);
        }
        equal
    }
}
