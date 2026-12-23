//! C2-W-088, C2-I-089: the leading caret of link and span text behind a text `^[` stays bare where the pair forms bare.

use super::super::check::forms_in_pending_note;
use super::super::node::{N, children, descendants, id, text};
use super::super::{SavedGroup, group_node_ids};
use super::{StageB, fits_budget};
use crate::ast::NodeKind;
use crate::write::grammar::{self, byte};
use crate::write::node::kind;
use std::collections::HashSet;

impl<'t> StageB<'_, 't, '_> {
    /// The first write of the group, with the carets bare where all form behind a text note for certain. Says whether
    /// that text reads back; if it does not, the group is written again with every caret escaped.
    pub(super) fn write_first(&mut self) -> bool {
        let losses = self.w.sp.losses.len();
        self.w.notes.group = Some(self.group);
        self.write();
        self.w.notes.group = None;
        if !self.holds_bare_caret() {
            return false;
        }
        if self.reads_back(losses) {
            return true;
        }
        for (pair, _) in &self.w.notes.pairs {
            self.w.notes.bare.remove(&id(*pair));
        }
        self.write();
        false
    }

    fn holds_bare_caret(&self) -> bool {
        let first = self.w.notes.pairs.first();
        first.is_some_and(|(pair, _)| self.w.notes.bare.contains(&id(*pair)))
    }

    /// Whether the written group reads back without a new loss.
    fn reads_back(&mut self, losses: usize) -> bool {
        self.round.equal = false;
        if self.w.sp.losses.len() == losses && fits_budget(self.w, self.first) {
            self.compare();
        }
        self.round.equal && self.w.sp.losses.len() == losses
    }

    /// Stage B places the backslash of a leading caret as it writes, before a parse missed the pair. In a group without
    /// a loss, a caret behind a text `^[` loses it again where the pair forms bare: there it is a defect (C2-W-088).
    pub(super) fn bare_note_carets(&mut self) {
        if self.w.notes.pairs.is_empty() {
            return;
        }
        let settled = self.w.sp.losses.len() > self.reported || self.holds_bare_caret();
        let pairs = std::mem::take(&mut self.w.notes.pairs);
        if settled {
            return;
        }
        // The bare candidate of C2-W-088 takes no escape at all.
        if (self.holds_other_escapes(&pairs) && self.write_bare(&pairs, Kept::None))
            || self.holds_closer()
            || (self.holds_opener() && self.write_bare(&pairs, Kept::NoOpeners))
            || self.write_bare(&pairs, Kept::Others)
        {
            return;
        }
        // The label of the others may read as a footnote key.
        let certain: Vec<_> = pairs
            .iter()
            .copied()
            .filter(|&(pair, _)| forms_in_pending_note(children(pair)))
            .collect();
        if !certain.is_empty() && certain.len() < pairs.len() {
            self.write_bare(&certain, Kept::Others);
        }
    }

    /// Whether the group holds an escape that is no leading caret of `pairs`.
    fn holds_other_escapes(&self, pairs: &[(N<'t>, N<'t>)]) -> bool {
        let carets: HashSet<_> = pairs.iter().map(|(_, first)| id(*first)).collect();
        group_node_ids(self.w, self.group).iter().any(|node| {
            let escapes = self.w.sp.escapes.get(node);
            escapes.is_some_and(|list| list.iter().any(|&at| at != 0 || !carets.contains(node)))
        })
    }

    /// Whether a closer is escaped: beside those of a note, C2-W-125 case eight has decided which carets stay bare.
    fn holds_closer(&self) -> bool {
        self.escaped_texts().iter().any(|(text, escapes)| {
            escapes
                .iter()
                .any(|&at| text.as_bytes().get(at) == Some(&byte::RBRACKET))
        })
    }

    fn holds_opener(&self) -> bool {
        self.escaped_texts()
            .iter()
            .any(|(text, escapes)| escapes.iter().any(|&at| opens_note(text, at)))
    }

    fn escaped_texts(&self) -> Vec<(&'t str, &[usize])> {
        let texts = self.texts().into_iter();
        texts
            .filter_map(|node| Some((text(node), self.w.sp.escapes.get(&id(node))?.as_slice())))
            .collect()
    }

    fn texts(&self) -> Vec<N<'t>> {
        let mut nodes = Vec::new();
        for node in self.group {
            descendants(node, &mut nodes);
        }
        nodes.retain(|n| kind(*n) == NodeKind::Text);
        nodes
    }

    /// Writes the group with the carets of `pairs` bare and the escapes `kept`, where that reads back without a loss.
    fn write_bare(&mut self, pairs: &[(N<'t>, N<'t>)], kept: Kept) -> bool {
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        match kept {
            Kept::None => {
                for node in group_node_ids(self.w, self.group).iter() {
                    self.w.sp.escapes.remove(node);
                }
            }
            Kept::Others | Kept::NoOpeners => {
                if matches!(kept, Kept::NoOpeners) {
                    for node in self.texts() {
                        if let Some(escapes) = self.w.sp.escapes.get_mut(&id(node)) {
                            escapes.retain(|&at| !opens_note(text(node), at));
                        }
                    }
                }
                for (_, first) in pairs {
                    if let Some(escapes) = self.w.sp.escapes.get_mut(&id(*first)) {
                        escapes.retain(|&at| at != 0);
                    }
                }
            }
        }
        self.w
            .notes
            .bare
            .extend(pairs.iter().map(|(pair, _)| id(*pair)));
        let first = self.first;
        self.first &= !self.w.blank_first;
        self.write();
        let equal = self.reads_back(losses);
        self.first = first;
        if !equal {
            for (pair, _) in pairs {
                self.w.notes.bare.remove(&id(*pair));
            }
            saved.restore(self.w, losses, self.group);
        }
        equal
    }
}

/// Whether an escape at `at` makes a `^\[`.
fn opens_note(text: &str, at: usize) -> bool {
    let before = at.checked_sub(1).and_then(|start| text.get(start..));
    before.is_some_and(|rest| rest.starts_with(grammar::INLINE_NOTE))
}

/// Which escapes of the group stand beside the bare carets.
#[derive(Clone, Copy)]
enum Kept {
    None,
    /// The others without those of the note openers, which only an escaped caret may need.
    NoOpeners,
    Others,
}
