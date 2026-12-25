//! C2-W-088, C2-I-089: the leading caret of link and span text behind a text `^[` stays bare where the pair forms bare.

use super::super::check::forms_in_pending_note;
use super::super::node::{N, descendants, for_each_slot, id, text};
use super::super::note_pairs::pairs_behind_note;
use super::super::{SavedGroup, group_node_ids};
use super::{GroupReads, Round, StageB, Writer, fits_budget, texts_inside};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{self, byte};
use crate::write::node::kind;
use std::collections::HashSet;

/// C2-W-133: each turn writes and reads the whole group, so their number does not grow with the group.
const BARE_TURNS: usize = 4;

/// [`StageB::bare_note_carets`] for a group that reads back with authored blocks.
pub(in crate::write) fn bare_carets_beside_authored<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reads: GroupReads<'_>,
) {
    let mut pairs = pairs_behind_note(group);
    let leaves = &w.authored_leaves.contents;
    let authored = texts_inside(group, |node| leaves.contains_key(&id(node)));
    pairs.retain(|(_, text)| !authored.contains(&id(*text)));
    w.notes.pairs = pairs;
    StageB::new(w, (doc, group, first), reads).bare_note_carets();
}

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
    pub(super) fn reads_back(&mut self, losses: usize) -> bool {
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
        // The bare candidate of C2-W-088 takes no escape at all. Beside an authored block it says nothing about the
        // group, which takes escapes there.
        let is_whole = self.w.authored_leaves.contents.is_empty();
        if is_whole && self.holds_other_escapes(&pairs) && self.write_bare(&pairs, &Kept::None) {
            return;
        }
        let certain = self.certain_pairs(&pairs);
        if self.holds_closer(&pairs) {
            self.write_bare_openers(&pairs, &certain);
            return;
        }
        if (holds_opener(self.w, &self.texts())
            && self.write_bare(&pairs, &Kept::NoOpeners(self.texts())))
            || self.write_bare(&pairs, &Kept::Others)
        {
            return;
        }
        if !certain.is_empty() && certain.len() < pairs.len() {
            self.write_bare(&certain, &Kept::Others);
        }
        self.write_bare_in_turn(&pairs);
    }

    /// The pairs whose label reads as no footnote key.
    fn certain_pairs(&self, pairs: &[(N<'t>, N<'t>)]) -> Vec<(N<'t>, N<'t>)> {
        let forms = |pair| forms_in_pending_note(self.w, pair);
        pairs
            .iter()
            .copied()
            .filter(|&(pair, _)| forms(pair))
            .collect()
    }

    /// C2-W-125 case eight: with its early closers escaped, a text `^[` before a caret pair needs no backslash of its
    /// own. The carets that are `certain` lose theirs with it where the group reads back so.
    fn write_bare_openers(&mut self, pairs: &[(N<'t>, N<'t>)], certain: &[(N<'t>, N<'t>)]) -> bool {
        let carets = pairs.iter().map(|(pair, _)| id(*pair)).collect();
        let mut before = Vec::new();
        for node in self.group {
            texts_beside(node, &carets, Beside::Before, &mut before);
        }
        let escaped = |(_, first): &(N<'t>, N<'t>)| self.w.escapes_of(*first).contains(&0);
        if !pairs.iter().any(escaped) || !holds_opener(self.w, &before) {
            return false;
        }
        let kept = Kept::NoOpeners(before);
        [certain, &[]]
            .into_iter()
            .any(|bare| fits_budget(self.w, self.first) && self.write_bare(bare, &kept))
    }

    /// C2-W-088: a pair that needs its backslash does not keep that of the others, so the first remaining pairs lose
    /// theirs one by one where the group still reads back.
    fn write_bare_in_turn(&mut self, pairs: &[(N<'t>, N<'t>)]) {
        let escaped: Vec<_> = pairs
            .iter()
            .copied()
            .filter(|(pair, _)| !self.w.notes.bare.contains(&id(*pair)))
            .take(BARE_TURNS)
            .collect();
        for pair in escaped {
            if !fits_budget(self.w, self.first) {
                return;
            }
            self.write_bare(&[pair], &Kept::Others);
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

    /// Whether a closer of the note is escaped: beside those, C2-W-125 case eight has decided which carets stay bare.
    fn holds_closer(&self, pairs: &[(N<'t>, N<'t>)]) -> bool {
        let carets = pairs.iter().map(|(pair, _)| id(*pair)).collect();
        let mut beside = Vec::new();
        for node in self.group {
            texts_beside(node, &carets, Beside::Both, &mut beside);
        }
        beside.into_iter().any(|node| {
            let value = text(node).as_bytes();
            let escapes = self.w.escapes_of(node);
            escapes
                .iter()
                .any(|&at| value.get(at) == Some(&byte::RBRACKET))
        })
    }

    pub(super) fn texts(&self) -> Vec<N<'t>> {
        let mut nodes = Vec::new();
        for node in self.group {
            descendants(node, &mut nodes);
        }
        nodes.retain(|n| kind(*n) == NodeKind::Text);
        nodes
    }

    /// Writes the group with the carets of `pairs` bare and the escapes `kept`, where that reads back without a loss.
    fn write_bare(&mut self, pairs: &[(N<'t>, N<'t>)], kept: &Kept<'t>) -> bool {
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        match kept {
            Kept::None => {
                for node in group_node_ids(self.w, self.group).iter() {
                    self.w.sp.escapes.remove(node);
                }
            }
            Kept::Others | Kept::NoOpeners(_) => {
                if let Kept::NoOpeners(texts) = kept {
                    for node in texts {
                        if let Some(escapes) = self.w.sp.escapes.get_mut(&id(*node)) {
                            escapes.retain(|&at| !opens_note(text(*node), at));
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

/// C2-W-125 case eight: an escaped note opener lets a pair behind it read as a footnote. Where every step lost a node
/// so, the group is written once more with the openers bare. True where it reads back; the caller takes the losses of
/// the group back.
pub(in crate::write) fn keep_lost_pairs<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reported: usize,
    reads: GroupReads<'_>,
) -> bool {
    // A collapsed reference counts here too: its key is its text, so the write looked for no pair.
    let pairs = pairs_behind_note(group);
    if pairs.is_empty() {
        return false;
    }
    let lost = w.sp.losses.get(reported..).unwrap_or_default().iter();
    let nodes: Vec<_> = lost
        .filter_map(|loss| loss.node)
        .filter(|node| !w.sources.line_ends.contains(node))
        .collect();
    if nodes.is_empty() {
        return false;
    }
    let lost: Vec<_> = nodes
        .into_iter()
        .filter_map(|node| Some((node, w.sp.lost.remove(node)?)))
        .collect();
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
        reported,
        w,
        doc,
        group,
        first,
        round,
        restart: None,
        restarted: false,
        context_blank: false,
    };
    let certain = stage.certain_pairs(&pairs);
    let kept = stage.holds_closer(&pairs) && stage.write_bare_openers(&pairs, &certain);
    if !kept {
        w.sp.lost.0.extend(lost);
    }
    kept
}

/// Which texts of an inline list count for the pair in it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Beside {
    Both,
    Before,
}

/// Adds the texts beside each pair of `carets`, or beside a node that holds one, to `texts`: a note stays pending
/// through the nodes it stands before. Says whether `node` is or holds such a pair.
fn texts_beside<'t>(
    node: N<'t>,
    carets: &HashSet<usize>,
    side: Beside,
    texts: &mut Vec<N<'t>>,
) -> bool {
    if carets.contains(&id(node)) {
        return true;
    }
    let mut found = false;
    for_each_slot(node, false, &mut |slot, _, _| {
        let mut last = None;
        for (at, child) in slot.iter().enumerate() {
            if texts_beside(child, carets, side, texts) {
                last = Some(at);
            }
        }
        if let Some(last) = last {
            let end = if side == Beside::Both {
                slot.len()
            } else {
                last
            };
            let beside = slot.iter().take(end);
            texts.extend(beside.filter(|child| kind(*child) == NodeKind::Text));
            found = true;
        }
    });
    found
}

/// Whether a `^[` of `texts` is written as `^\[`.
fn holds_opener(w: &Writer<'_>, texts: &[N<'_>]) -> bool {
    texts.iter().any(|&node| {
        let escapes = w.escapes_of(node);
        escapes.iter().any(|&at| opens_note(text(node), at))
    })
}

/// Whether an escape at `at` makes a `^\[`.
fn opens_note(text: &str, at: usize) -> bool {
    let before = at.checked_sub(1).and_then(|start| text.get(start..));
    before.is_some_and(|rest| rest.starts_with(grammar::INLINE_NOTE))
}

/// Which escapes of the group stand beside the bare carets.
enum Kept<'t> {
    None,
    /// The others without those of the note openers in these texts, which only an escaped caret may need.
    NoOpeners(Vec<N<'t>>),
    Others,
}
