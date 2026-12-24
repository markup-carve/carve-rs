//! C2-W-005, C2-W-097: the alt text of an image behind a text `^[`, which can read otherwise than on its own.

use super::super::SavedGroup;
use super::super::node::text;
use super::StageB;
use crate::hash::AddrSet;
use crate::write::grammar;

/// C2-W-133: each turn writes and reads the whole group, so their number does not grow with the group.
const ALT_TURNS: usize = 4;

impl StageB<'_, '_, '_> {
    /// An image takes another spelling of its alt text only where the one C2-W-097 names does not read back in the
    /// document. The write tested it without the open note in front, so a settled group tries the named form again.
    pub(super) fn clause_alts(&mut self) {
        // Each write of the group adds its images in document order.
        let mut seen = AddrSet::default();
        let mut images = std::mem::take(&mut self.w.notes.other_alts);
        images.retain(|image| seen.insert(*image));
        if images.is_empty()
            || self.w.sp.losses.len() > self.reported
            || !self
                .texts()
                .iter()
                .any(|node| text(*node).contains(grammar::INLINE_NOTE))
        {
            return;
        }
        if self.write_clause_alts(&images) || images.len() == 1 {
            return;
        }
        for image in images.iter().take(ALT_TURNS) {
            self.write_clause_alts(&[*image]);
        }
    }

    fn write_clause_alts(&mut self, images: &[usize]) -> bool {
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        self.w.notes.clause_alts.extend(images);
        let first = self.first;
        self.first &= !self.w.blank_first;
        self.write();
        let equal = self.reads_back(losses);
        self.first = first;
        if !equal {
            for image in images {
                self.w.notes.clause_alts.remove(image);
            }
            saved.restore(self.w, losses, self.group);
        }
        equal
    }
}
