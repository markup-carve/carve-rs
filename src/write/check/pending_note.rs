//! C2-W-125 case eight: the text notes that stay pending before a caret pair, and the closers that would end them.

use super::super::node::{
    N, attrs, children, for_each_slot, id, is_break, s, text, written_inlines,
};
use super::super::state::{NoteRepair, Writer};
use super::brackets::holds_caret_pair;
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::grammar::{self, byte, ch};
use crate::write::inline::escape_lone_link_brackets;
use crate::write::node::kind;

/// C2-I-087, C2-I-089: whether a pending note can let the pair of `kids`, whose text starts with a caret, form. It
/// cannot where the label behind `[^` is a footnote key: it has content and no `]` before the closer of the pair.
pub fn forms_in_pending_note(kids: Arr<'_>) -> bool {
    is_blank(kids) || !spells_key(kids.iter(), &mut 0)
}

/// Whether the label is a caret alone, with blanks and breaks behind it.
fn is_blank(kids: Arr<'_>) -> bool {
    let blank = |text: &str| text.trim_matches([' ', '\t', '\n']).is_empty();
    kids.iter().enumerate().all(|(at, node)| match kind(node) {
        NodeKind::SoftBreak | NodeKind::HardBreak => true,
        NodeKind::Text if at == 0 => text(node).strip_prefix(ch::CARET).is_some_and(blank),
        NodeKind::Text => blank(text(node)),
        _ => false,
    })
}

/// Whether the written content is certain to hold neither a bare `]` nor a line comment, which leaves the label open
/// (C2-I-077). A text `]` without its `[` takes a backslash, except in a literal attribute block.
fn spells_key<'t>(nodes: impl IntoIterator<Item = N<'t>>, depth: &mut usize) -> bool {
    nodes.into_iter().all(|node| {
        let value = text(node);
        match kind(node) {
            _ if value.contains(grammar::LINE_COMMENT) || !attribute_free(node) => false,
            NodeKind::Text => {
                !(value.contains(ch::LBRACE) || value.contains(ch::RBRACE))
                    && value.bytes().all(|b| {
                        *depth += usize::from(b == byte::LBRACKET);
                        b != byte::RBRACKET || *depth == 0
                    })
            }
            NodeKind::Code => !value.contains(ch::RBRACKET),
            NodeKind::SoftBreak
            | NodeKind::HardBreak
            | NodeKind::NonBreakingSpace
            | NodeKind::SmartPunctuation => true,
            mark => grammar::delimiter(mark).is_some() && spells_key(children(node), depth),
        }
    })
}

/// Whether every caret link among `siblings` counts, and each `]` of the outermost note is a closer. So it is beside a
/// brace, where a literal attribute block can hold brackets that close nothing (C2-I-033), and where a footnote key
/// label stands beside a pair that forms, and where the label of a pair may still spell a key.
pub(super) fn every_caret_counts<'t>(siblings: impl Iterator<Item = N<'t>>) -> bool {
    let (mut key, mut forms) = (false, false);
    for k in siblings {
        if kind(k) == NodeKind::Text && may_quote_brackets(text(k)) {
            return true;
        }
        if kind(k) == NodeKind::Link {
            if holds_caret_pair(k, false) {
                if children(k).iter().any(spelling_varies) {
                    return true;
                }
                forms = true;
            } else {
                key |= holds_caret_pair(k, true);
            }
        }
    }
    key && forms
}

/// C2-I-033: only a value of an attribute block holds brackets that close nothing, so a text with no brace, or with
/// neither a quote nor the `=` of a bare value, has none.
fn may_quote_brackets(value: &str) -> bool {
    value.contains(ch::LBRACE) && value.contains(['"', '\'', '='])
}

/// A hard break is a backslash or a space by its place, and `%%` a comment only behind a blank.
fn spelling_varies(node: N<'_>) -> bool {
    kind(node) == NodeKind::HardBreak
        || kind(node) == NodeKind::Text && text(node).contains(grammar::LINE_COMMENT)
}

fn attribute_free(node: N<'_>) -> bool {
    attrs(node).is_none() && s(node, "lang").is_none() && s(node, "dir").is_none()
}

pub fn seed_text_note_closers<'t>(w: &mut Writer<'t>, group: Arr<'t>) -> usize {
    let mut found = Vec::new();
    let mut links = Vec::new();
    let mut keys = Vec::new();
    let mut pending: Vec<N<'t>> = group.iter().collect();
    while let Some(node) = pending.pop() {
        for_each_slot(node, false, &mut |kids, _, _| {
            scan_text_note_closers(w, kids, &mut found, &mut links);
            footnote_key_links(kids, &mut keys);
            pending.extend(kids.iter());
        });
    }
    let count = found.len();
    for (n, at) in found {
        w.add_escape(n, at);
    }
    // C2-W-125 case five: the lone brackets of these labels take their backslash in the fallback too.
    for link in keys {
        escape_lone_link_brackets(w, link);
    }
    w.notes.case_eight.extend(links.into_iter().map(id));
    count
}

/// The links behind a text note whose label a pending note reads as a footnote key.
fn footnote_key_links<'t>(kids: Arr<'t>, keys: &mut Vec<N<'t>>) {
    if every_caret_counts(kids.iter()) {
        return;
    }
    let mut noted = false;
    for k in kids {
        noted |= kind(k) == NodeKind::Text && text(k).contains(grammar::INLINE_NOTE);
        if noted
            && kind(k) == NodeKind::Link
            && children(k)
                .first()
                .is_some_and(|n| kind(n) == NodeKind::Text && text(n).starts_with(ch::CARET))
            && !forms_in_pending_note(children(k))
        {
            keys.push(k);
        }
    }
}

fn scan_text_note_closers<'t>(
    w: &Writer<'_>,
    kids: Arr<'t>,
    found: &mut Vec<(N<'t>, usize)>,
    links: &mut Vec<N<'t>>,
) {
    let every = every_caret_counts(kids.iter());
    let pair = |k| kind(k) == NodeKind::Link && holds_caret_pair(k, every);
    if !kids.iter().any(pair) {
        return;
    }
    let mut scan = NoteScan {
        opaque: every,
        ..NoteScan::default()
    };
    let last_closer = kids.iter().rposition(holds_closer);
    for (at, k) in kids.iter().enumerate() {
        if kind(k) == NodeKind::Text {
            scan.text(k, last_closer.is_some_and(|last| last > at), found);
        } else if kind(k) == NodeKind::Code {
            // A code span holds no bracket of the note and bounds none.
        } else if scan.kept && !is_break(Some(k)) {
            scan.nested(k);
        } else if pair(k) && scan.keep(found) {
            // Beside such a pair a link that spells a footnote key counts too, but its caret takes a backslash.
            if !grammar::content_label(k)
                && bare_authored_caret(w, k)
                && (w.beside_note.repair == NoteRepair::Candidates || holds_caret_pair(k, false))
            {
                links.push(k);
            }
        } else if !is_break(Some(k)) {
            // Another node between the closer and the link leaves case eight to the rounds.
            scan.reset();
        }
    }
    scan.flush(found);
}

/// Whether a text of `node` holds a `]`, also in a pair behind it, whose brackets pair with those around it.
fn holds_closer(node: N<'_>) -> bool {
    if kind(node) == NodeKind::Text {
        return text(node).contains(ch::RBRACKET);
    }
    !grammar::bracket_construct(kind(node)) && written_inlines(node).into_iter().any(holds_closer)
}

/// The `[` of `value` that no `]` behind them closes.
fn lone_openers(value: &[u8]) -> Vec<usize> {
    let mut open = Vec::new();
    for (at, &b) in value.iter().enumerate() {
        if b == byte::LBRACKET {
            open.push(at);
        } else if b == byte::RBRACKET {
            open.pop();
        }
    }
    open
}

/// C2-W-075: a reference written as it was authored keeps its caret as spelled, so only a bare one takes case eight.
fn bare_authored_caret(w: &Writer<'_>, link: V<'_>) -> bool {
    w.recorded_raw(link)
        .is_none_or(|raw| raw.starts_with(grammar::NOTE_REF))
}

/// The text notes that `scan_text_note_closers` reads. With its closers escaped a note stays open, so each `]` at its own
/// depth closes it early, also behind the caret link.
#[derive(Default)]
struct NoteScan<'t> {
    /// The brackets open now, true for that of a `^[`.
    open: Vec<bool>,
    closers: Vec<(N<'t>, usize)>,
    /// The last note has not closed yet, so a `^[` in it is an ordinary bracket (C2-I-089).
    inside: bool,
    /// A caret link stands behind the notes, so they stay pending.
    kept: bool,
    /// `every_caret_counts` holds for the siblings.
    opaque: bool,
}

impl<'t> NoteScan<'t> {
    /// `closed_later`: a text behind this one holds a `]`, which may close a bracket this one leaves open.
    fn text(&mut self, node: N<'t>, closed_later: bool, found: &mut Vec<(N<'t>, usize)>) {
        let b = text(node).as_bytes();
        let mut lone = if closed_later {
            Vec::new()
        } else {
            lone_openers(b)
        }
        .into_iter()
        .peekable();
        for (at, &byte) in b.iter().enumerate() {
            let caret = at.checked_sub(1).and_then(|k| b.get(k)) == Some(&byte::CARET);
            let alone = lone.next_if_eq(&at).is_some();
            match byte {
                // An ordinary bracket that nothing closes pairs with no `]`, so it bounds no note.
                byte::LBRACKET if !caret && alone => {}
                byte::LBRACKET => self.opener(caret, found),
                byte::RBRACKET => self.closer(node, at),
                _ => {}
            }
        }
    }

    /// A `[`, behind a caret or not.
    fn opener(&mut self, caret: bool, found: &mut Vec<(N<'t>, usize)>) {
        let note = caret
            && !self.inside
            && (!self.opaque || self.open.is_empty())
            && self.open.last() != Some(&false);
        if note && self.kept {
            self.flush(found);
        }
        if note || !self.open.is_empty() {
            self.open.push(note);
            self.inside |= note;
        }
    }

    fn closer(&mut self, node: N<'t>, at: usize) {
        match self.open.last() {
            Some(true) => {
                self.closers.push((node, at));
                self.inside = false;
            }
            Some(false) => {
                self.open.pop();
            }
            None => {}
        }
    }

    /// A node that bounds no brackets, as an emphasis: its brackets pair with those around it. One of its own that ends
    /// the note leaves the group to the rounds.
    fn nested(&mut self, node: N<'t>) {
        if grammar::bracket_construct(kind(node)) {
            return;
        }
        for child in written_inlines(node) {
            if kind(child) == NodeKind::Text && may_quote_brackets(text(child)) {
                self.reset();
                return;
            }
            for b in text(child)
                .bytes()
                .filter(|_| kind(child) == NodeKind::Text)
            {
                if b == byte::LBRACKET {
                    self.open.push(false);
                } else if b == byte::RBRACKET && self.open.last() == Some(&false) {
                    self.open.pop();
                }
            }
            self.nested(child);
        }
    }

    /// At the first caret link: moves the early closers before it to `found`. False where no note closed early.
    fn keep(&mut self, found: &mut Vec<(N<'t>, usize)>) -> bool {
        let kept = !self.closers.is_empty();
        found.append(&mut self.closers);
        self.kept = kept && !self.opaque;
        if kept && self.opaque {
            self.reset();
        }
        kept
    }

    /// The closers behind the caret link end the outermost note only where each pending note has one.
    fn flush(&mut self, found: &mut Vec<(N<'t>, usize)>) {
        let notes = self.open.iter().filter(|note| **note).count();
        if self.kept && self.closers.len() >= notes {
            found.append(&mut self.closers);
        }
        self.reset();
    }

    fn reset(&mut self) {
        *self = Self {
            opaque: self.opaque,
            ..Self::default()
        };
    }
}
