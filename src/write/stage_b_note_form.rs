//! C2-W-125 case eight, C2-I-089: the complete candidate for a leaf in which a text `^[` keeps the caret pair of a
//! collapsed reference ordinary. The key of that reference spells its caret, so only the text around it is escaped.

use super::super::check::{Check, forms_in_pending_note};
use super::super::node::{N, children, for_each_slot, id, is_inline_parent, kind, text};
use super::super::note_pairs::leading_caret_text;
use super::super::repair::SavedGroup;
use super::super::state::Writer;
use super::{StageB, collapsed_reference_texts};
use crate::ast::NodeKind;
use crate::view::Arr;
use crate::write::grammar::{self, byte};
use std::collections::HashSet;

type Place<'t> = (N<'t>, usize);

/// Which text `^[` stay bare: all that have a caret pair behind them, as in the bulk candidate, or only the nearest one
/// before each pair. The bare parse reports the others, so the reported-openers-only candidate escapes them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeptNotes {
    All,
    Nearest,
}

/// The bracket escapes of the texts of one leaf, which replace the ones they have.
#[derive(Default)]
struct NoteForm<'t> {
    texts: Vec<N<'t>>,
    escapes: Vec<Place<'t>>,
    /// The bracket of each text `^[` that stays bare.
    bare: HashSet<(usize, usize)>,
    /// For each open bracket, whether it is one of `bare`.
    open: Vec<bool>,
}

impl<'t> StageB<'_, 't, '_> {
    /// Tries the forms on the leaf blocks of a group whose bulk candidate did not read back. True where the group is
    /// settled; otherwise it is left as it was.
    pub(super) fn settle_note_form(&mut self) -> bool {
        let leaves = leaf_blocks(self.group);
        let mut last = 0;
        for keep in [KeptNotes::All, KeptNotes::Nearest] {
            let forms: Vec<_> = leaves
                .iter()
                .filter_map(|leaf| leaf_form(self.w, *leaf, keep))
                .collect();
            let kept = forms.iter().map(|form| form.bare.len()).sum();
            if kept == last {
                return false;
            }
            last = kept;
            let saved = SavedGroup::new(self.w, self.group);
            let losses = self.w.sp.losses.len();
            self.place(&forms);
            if self.read_candidate().is_none() || self.round.equal {
                return true;
            }
            saved.restore(self.w, losses, self.group);
        }
        false
    }

    fn place(&mut self, forms: &[NoteForm<'t>]) {
        // The keys of the labels keep their brackets, so a form takes the escapes off those texts too.
        let labels = collapsed_reference_texts(self.group);
        let texts = forms.iter().flat_map(|form| form.texts.iter().copied());
        let formed: HashSet<_> = texts.map(id).chain(labels).collect();
        for node in self.texts() {
            if formed.contains(&id(node))
                && let Some(escapes) = self.w.sp.escapes.get_mut(&id(node))
            {
                escapes.retain(|&at| !is_note_mark(node, at));
            }
        }
        for &(node, at) in forms.iter().flat_map(|form| &form.escapes) {
            self.w.add_escape(node, at);
        }
    }

    /// Adds what the failed parses ask for beside the labels and the bare `^[`, for a few rounds. True where the group
    /// is settled; otherwise it is left as it was.
    pub(super) fn settle_note_rounds(&mut self, rounds: usize) -> bool {
        let labels = collapsed_reference_texts(self.group);
        let saved = SavedGroup::new(self.w, self.group);
        let losses = self.w.sp.losses.len();
        let mut found = self.read_candidate();
        for _ in 0..rounds {
            let Some(check) = found.filter(|_| !self.round.equal) else {
                return true;
            };
            let asked = asked_beside_labels(self.w, &check, &labels);
            if asked.is_empty() {
                break;
            }
            for (node, at) in asked {
                self.w.add_escape(node, at);
            }
            found = self.read_candidate();
        }
        if self.round.equal {
            return true;
        }
        saved.restore(self.w, losses, self.group);
        false
    }
}

pub(super) fn asked_beside_labels<'t>(
    w: &Writer<'_>,
    check: &Check<'t>,
    labels: &HashSet<usize>,
) -> Vec<Place<'t>> {
    let asked = check.escapes.iter().copied().filter(|&(node, at)| {
        !labels.contains(&id(node))
            && w.escapes_of(node).binary_search(&at).is_err()
            && !opens_note(text(node).as_bytes(), at)
    });
    asked.collect()
}

pub(super) fn leaf_blocks(group: Arr<'_>) -> Vec<N<'_>> {
    let mut leaves = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(node) = pending.pop() {
        if is_inline_parent(node) {
            leaves.push(node);
        } else {
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
    }
    leaves
}

fn opens_note(value: &[u8], at: usize) -> bool {
    value.get(at) == Some(&byte::LBRACKET)
        && at.checked_sub(1).and_then(|before| value.get(before)) == Some(&byte::CARET)
}

fn is_note_mark(node: N<'_>, at: usize) -> bool {
    let mark = text(node).as_bytes().get(at);
    mark.is_some_and(|b| matches!(*b, byte::LBRACKET | byte::RBRACKET | byte::CARET))
}

fn is_label(node: N<'_>) -> bool {
    kind(node) == NodeKind::Link && grammar::content_label(node)
}

/// Whether `node` or a node below it is a link or span whose leading caret a pending `^[` lets form.
fn holds_caret_pair(w: &Writer<'_>, node: N<'_>) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if matches!(kind(node), NodeKind::Link | NodeKind::Span)
            && leading_caret_text(node).is_some()
            && forms_in_pending_note(w, node)
        {
            return true;
        }
        if kind(node) != NodeKind::InlineFootnote {
            for_each_slot(node, false, &mut |slot, _, _| pending.extend(slot.iter()));
        }
    }
    false
}

/// `None` where the rounds place the escapes: no bracket or caret of `leaf` has one, every opener stays bare, or a
/// bracket in another node pairs in ways that only the rounds follow.
fn leaf_form<'t>(w: &Writer<'_>, leaf: N<'t>, keep: KeptNotes) -> Option<NoteForm<'t>> {
    let nodes = children(leaf);
    let escaped = |node: N<'_>| w.escapes_of(node).iter().any(|&at| is_note_mark(node, at));
    let mut texts = Vec::new();
    super::plain::texts_below(nodes, &mut texts);
    if !texts.iter().any(|node| escaped(*node)) {
        return None;
    }
    let pairs: Vec<_> = (nodes.iter())
        .map(|node| is_label(node) && holds_caret_pair(w, node))
        .collect();
    let bare = kept_notes(nodes, &pairs, keep);
    let last = pairs.iter().rposition(|pair| *pair)?;
    let late = nodes.iter().skip(last + 1);
    let opens_late = late
        .filter(|node| kind(*node) == NodeKind::Text)
        .any(|node| text(node).contains(grammar::INLINE_NOTE));
    if bare.is_empty() || !opens_late || nodes.iter().any(holds_other_bracket) {
        return None;
    }
    let mut form = NoteForm {
        bare,
        ..NoteForm::default()
    };
    for (at, node) in nodes.iter().enumerate() {
        if kind(node) == NodeKind::Text {
            form.read(node, nodes.get(at + 1));
        }
    }
    Some(form)
}

fn holds_other_bracket(node: N<'_>) -> bool {
    if kind(node) == NodeKind::Text || is_label(node) {
        return false;
    }
    let mut texts = Vec::new();
    for_each_slot(node, false, &mut |slot, _, _| {
        super::plain::texts_below(slot, &mut texts);
    });
    (texts.iter()).any(|node| text(*node).bytes().any(is_bracket))
}

fn is_bracket(b: u8) -> bool {
    matches!(b, byte::LBRACKET | byte::RBRACKET)
}

/// The bracket of each text `^[` of `nodes` that stays bare for one of the `pairs`.
fn kept_notes(nodes: Arr<'_>, pairs: &[bool], keep: KeptNotes) -> HashSet<(usize, usize)> {
    let mut kept = HashSet::new();
    let mut pending = Vec::new();
    for (node, pair) in nodes.iter().zip(pairs) {
        if kind(node) == NodeKind::Text {
            let notes = text(node).match_indices(grammar::INLINE_NOTE);
            pending.extend(notes.map(|(at, _)| (id(node), at + 1)));
        } else if *pair {
            match keep {
                KeptNotes::All => kept.extend(pending.drain(..)),
                KeptNotes::Nearest => kept.extend(pending.pop()),
            }
            pending.clear();
        }
    }
    kept
}

/// Reads the texts of one leaf with the bracket stack of C2-I-089.
impl<'t> NoteForm<'t> {
    fn read(&mut self, node: N<'t>, next: Option<N<'t>>) {
        self.texts.push(node);
        let value = text(node).as_bytes();
        for (at, &mark) in value.iter().enumerate() {
            if mark == byte::RBRACKET {
                self.close((node, at), value, next);
            } else if mark == byte::LBRACKET {
                let stays = self.bare.contains(&(id(node), at));
                let in_run = at.checked_sub(1).and_then(|k| value.get(k)) == Some(&mark);
                // C2-W-088: the opener of a kind is the first character of each run.
                if stays || in_run {
                    self.open.push(stays);
                } else {
                    self.escapes.push((node, at));
                }
            }
        }
    }

    fn close(&mut self, place: Place<'t>, value: &[u8], next: Option<N<'t>>) {
        let Some(&note) = self.open.last() else {
            return;
        };
        if !note {
            self.open.pop();
        }
        if note || takes_next(value, place.1, next) {
            self.escapes.push(place);
        }
    }
}

/// Whether a bracket pair that ends at `at` would take what follows as its tail, label or attributes.
fn takes_next(value: &[u8], at: usize, next: Option<N<'_>>) -> bool {
    match value.get(at + 1) {
        Some(b) => matches!(*b, b'(' | byte::LBRACKET | byte::LBRACE),
        None => next.is_some_and(|node| {
            matches!(
                kind(node),
                NodeKind::Link
                    | NodeKind::Span
                    | NodeKind::InlineFootnote
                    | NodeKind::InlineExtension
            )
        }),
    }
}
