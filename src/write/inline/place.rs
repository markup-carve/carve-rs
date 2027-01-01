//! C2-X-023, C2-X-049, C2-W-006: an inline source form is written only where it opens in the output. The character
//! that the parser finds before it decides that, so each list settles its sources while it writes them.

use super::edges::{empty_wrapper, invisible_text, written_fallback};
use super::line_end::LineEndsBehind;
use super::note_place::is_note_pending;
use super::{Arr, N, NodeKind, V, Writer, ch, children, id, kind, s, text};
use crate::chars::{is_flank_space, is_word};
use crate::hash::{AddrMap, AddrSet};
use crate::inline::line_comment_openers;
use crate::write::cell_rows::CellRows;
use crate::write::grammar::{self, LINE_COMMENT};
use crate::write::hidden_losses::is_written_slot;
use crate::write::node::{for_each_slot, is_break};
use crate::write::note_pairs::{is_lone_caret, lone_caret_opener};
use crate::write::repair::node_ids;
use crate::write::state::Loss;

/// C2-B-238: how a line of the text `:` and an inline extension is written, which reads as a leaf extension where the
/// colon is bare.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::write) enum LeafLines {
    #[default]
    Escaped,
    /// C2-W-088: as the bare candidate writes it, so that its parse reports the lines behind it too.
    Bare,
    /// Bare, and the group holds such a line.
    Written,
}

/// What the writer knows of the inline source forms of a tree.
#[derive(Clone, Default)]
pub struct Sources {
    /// Whether the form of a node reads back on its own, shared by delimiter lookahead and emission.
    pub(super) readable: AddrMap<usize, bool>,
    /// The nodes that the last write of their block put where no source form opens.
    pub closed: AddrSet<usize>,
    /// The nodes whose form the parse of the output did not give back at its place.
    pub refused: AddrSet<usize>,
    /// Whether whole blocks are written. A repair probe writes a part of a list, which tells no place.
    pub settling: bool,
    /// C2-W-088: what the bare candidate does with the colon of a line that reads as a leaf extension without its backslash.
    pub(in crate::write) leaf_lines: LeafLines,
    /// C2-B-144: whether the content of a line block is written, where `%%` is text.
    pub in_line_block: bool,
    /// C2-W-022: where a no-break space at the end of a list is written as U+00A0.
    pub(super) line_ends_behind: LineEndsBehind,
    /// C2-W-016, C2-W-022: the no-break spaces and the CRs that ended a line, where neither has a spelling.
    pub(in crate::write) line_ends: AddrSet<usize>,
    /// C2-W-088, C2-W-117: what a comparison read as absent or as another node, since no spelling gives it back: a break,
    /// or a text with the offset of the blanks that start its line.
    pub(in crate::write) unread: AddrMap<usize, Option<usize>>,
    /// Like `unread`: the soft breaks of the pipe cells and the blanks that start their rows.
    pub(in crate::write) cell_blanks: AddrMap<usize, Option<usize>>,
    /// The stand-ins that a comparison reads for the no-break spaces among `line_ends`.
    pub(in crate::write) read_ends: AddrSet<usize>,
    /// The rows of each cell of a pipe table whose content is not one line of its own.
    pub cell_rows: AddrMap<usize, CellRows>,
    /// C2-W-117: the hard breaks inside a form of a cell that no row crosses, where they have no spelling.
    pub held_breaks: AddrSet<usize>,
    /// C2-W-066: the tables written in a delimited form, where a cell keeps its line feeds in quotes.
    pub delimited_tables: AddrSet<usize>,
    /// C2-W-088: the pipe tables written with a comment in front of their first row, which reads back in front of the
    /// table. A comparison can stop before it meets them.
    pub(in crate::write) split_tables: AddrSet<usize>,
    /// C2-L-036: the tables written without a row.
    pub(in crate::write) rowless_tables: AddrSet<usize>,
    /// Where the next inline list starts.
    pub(super) list_start: Place,
    /// Where the last inline list ended.
    pub(super) list_end: Place,
}

impl Sources {
    /// Whether the source holds no node that every spelling loses, and no comment in front of its table.
    pub(super) fn read_back_whole(&self) -> bool {
        self.line_ends.is_empty()
            && self.unread.is_empty()
            && self.cell_blanks.is_empty()
            && self.split_tables.is_empty()
    }

    /// Whether the last write gave the fallback of the inline extension `node`. An unqualified one has none.
    pub fn gives_fallback(&self, node: V<'_>) -> bool {
        s(node, "name").is_some_and(|name| name.contains('.'))
            && (self.is_closed(node) || self.readable.get(&id(node)) != Some(&true))
    }

    /// C2-W-088: whether every spelling loses `node`, or the blanks at its start, so that its loss tells nothing about the
    /// spelling.
    pub(in crate::write) fn is_never_read(&self, node: usize) -> bool {
        self.line_ends.contains(&node) || self.unread.contains_key(&node)
    }

    /// Whether the form of the inline extension `node` opens nothing where it stands.
    pub(super) fn is_closed(&self, node: V<'_>) -> bool {
        self.closed.contains(&id(node)) || self.refused.contains(&id(node))
    }
}

/// Where an inline node stands in the output, as the parser finds it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Place {
    /// The character before it, past braced comments (C2-I-026).
    before: Option<char>,
    /// The character is a colon that no backslash can escape.
    fixed_colon: bool,
    /// C2-I-023: a line comment takes everything up to the end of the line.
    pub(super) in_comment: bool,
}

impl Place {
    /// Behind an opener. Any opener stands for all of them: none is a word character, a colon or a space.
    pub(super) const ENCLOSED: Self = Self {
        before: Some(ch::STRONG),
        fixed_colon: false,
        in_comment: false,
    };

    /// C2-I-090, C2-I-129: whether the colon of a source form opens nothing here.
    fn is_closed(self) -> bool {
        self.in_comment || self.fixed_colon || self.before.is_some_and(is_word)
    }

    /// C2-I-023: whether a line comment that starts a list here needs no space before it.
    pub(super) fn starts_comment(self) -> bool {
        self.before.is_none_or(|c| matches!(c, ' ' | '\t' | '\n'))
    }

    /// The place behind a space that the writer adds.
    pub(super) fn spaced(self) -> Self {
        self.marked(' ')
    }

    /// The place behind `mark`, which stands on the same line.
    pub(super) fn marked(self, mark: char) -> Self {
        Self {
            before: Some(mark),
            fixed_colon: false,
            ..self
        }
    }

    /// Whether the line comment `part` ends in a comment: its own, or one that opens inside it.
    fn ends_in_comment(self, part: &str) -> bool {
        let opens = |line: &str| !line_comment_openers(line).is_empty();
        // C2-I-024: `%%` directly after an opener is text.
        self.before.is_none_or(is_flank_space)
            || part
                .strip_prefix(LINE_COMMENT)
                .is_some_and(|rest| opens(&format!("xx{rest}")))
    }

    /// The place behind `node`, which was written as `part`.
    pub(super) fn behind(self, w: &mut Writer<'_>, node: V<'_>, part: &str) -> Self {
        w.sources.list_start = Place::default();
        if kind(node) == NodeKind::Text && !self.in_comment {
            return part.chars().next_back().map_or(self, |last| Self {
                before: Some(last),
                ..Self::default()
            });
        }
        if is_braced_comment(node) || (self.in_comment && !part.contains('\n')) {
            return self;
        }
        let end = std::mem::take(&mut w.sources.list_end);
        if is_transparent(w, node) {
            return end;
        }
        part.chars().next_back().map_or(self, |last| Self {
            before: Some(last),
            fixed_colon: kind(node) != NodeKind::Text && ends_in_bare_colon(part),
            in_comment: end.in_comment
                || (kind(node) == NodeKind::Comment
                    && !w.sources.in_line_block
                    && self.ends_in_comment(part)),
        })
    }
}

fn ends_in_bare_colon(part: &str) -> bool {
    part.strip_suffix(':').is_some_and(|rest| {
        let slashes = rest.len() - rest.trim_end_matches('\\').len();
        slashes.is_multiple_of(2)
    })
}

/// Decides the form of `nodes[at]`, which stands at `place`, and frees the extension behind it from a colon of text.
pub(super) fn settle(w: &mut Writer<'_>, nodes: &[V<'_>], at: usize, place: Place) {
    let Some(&node) = nodes.get(at).filter(|_| w.sources.settling) else {
        return;
    };
    if kind(node) == NodeKind::InlineExtension {
        if place.is_closed() {
            w.sources.closed.insert(id(node));
        } else if w.sources.closed.remove(&id(node)) && !w.sources.refused.contains(&id(node)) {
            drop_losses(w, node);
        }
    }
    if let Some(leaf) = last_text(w, node).filter(|leaf| text(*leaf).ends_with(':'))
        && first_leaf(w, nodes.get(at + 1..).unwrap_or_default().iter().copied())
            .is_some_and(|next| kind(next) == NodeKind::InlineExtension)
        && !stays_bare(w, nodes, at, place)
    {
        w.add_escape(leaf, text(leaf).len() - 1);
    }
}

/// Whether `nodes[at]` is the colon of a line that only the bare candidate writes as a leaf extension. No line stands
/// behind the last one, so that one keeps its backslash.
fn stays_bare(w: &mut Writer<'_>, nodes: &[V<'_>], at: usize, place: Place) -> bool {
    let is_bare = w.sources.leaf_lines != LeafLines::Escaped
        && matches!(place.before, None | Some('\n'))
        && nodes.get(at).is_some_and(|node| text(*node) == ":")
        && nodes
            .get(at + 1)
            .is_some_and(|node| kind(*node) == NodeKind::InlineExtension)
        && nodes.get(at + 2).is_some_and(|node| is_break(Some(*node)));
    if is_bare {
        w.sources.leaf_lines = LeafLines::Written;
    }
    is_bare
}

/// A repair opened the place of `node` again, so the losses of its fallback do not count. It is lost anew where the
/// source still does not read back.
fn drop_losses(w: &mut Writer<'_>, node: V<'_>) {
    let mut ids = Vec::new();
    node_ids(node, &mut ids);
    let mut count = 0;
    let mut dropped = AddrSet::default();
    for id in ids {
        if let Some(places) = w.sp.lost.remove(id) {
            count += places.len();
            dropped.insert(id);
        }
    }
    let is_dropped = |loss: &Loss| loss.node.is_some_and(|node| dropped.contains(&node));
    // The last write of the block gave them, so they stand near the end.
    let from_end = w.sp.losses.iter().rev().enumerate();
    let places = from_end.filter(|(_, loss)| is_dropped(loss));
    let Some((at, _)) = places.take(count).last() else {
        return;
    };
    let kept = w.sp.losses.len() - at - 1;
    let end = w.sp.losses.split_off(kept);
    let end = end.into_iter().filter(|loss| !is_dropped(loss));
    w.sp.losses.extend(end);
}

/// Gives the list that starts the output of `node` the place of the node, or the place behind its opener.
pub(super) fn enter(w: &mut Writer<'_>, node: V<'_>, place: Place) {
    w.sources.list_end = Place::default();
    w.sources.list_start = if kind(node) == NodeKind::Ruby || is_transparent(w, node) {
        place
    } else {
        place.marked(ch::STRONG)
    };
}

fn is_transparent(w: &mut Writer<'_>, node: V<'_>) -> bool {
    content(w, node).is_some()
}

/// The nodes that `node` writes without a mark of its own.
#[inline]
pub(in crate::write) fn content<'a>(w: &mut Writer<'_>, node: V<'a>) -> Option<Arr<'a>> {
    match kind(node) {
        NodeKind::SmallCaps => Some(children(node)),
        NodeKind::InlineExtension => written_fallback(w, node),
        _ => None,
    }
}

/// The slots of `node` that stand in the output. C2-X-023: a fallback replaces the other slots, a source form all.
pub(in crate::write) fn written_slots<'t>(w: &mut Writer<'_>, node: V<'t>) -> Vec<Arr<'t>> {
    if kind(node) == NodeKind::InlineExtension
        && s(node, "name").is_some_and(|name| name.contains('.'))
    {
        return written_fallback(w, node).into_iter().collect();
    }
    let mut slots = Vec::new();
    for_each_slot(node, true, &mut |slot, path, _| {
        if is_written_slot(node, path) {
            slots.push(slot);
        }
    });
    slots
}

/// The soft and hard breaks below `nodes` that stand in the output.
pub(in crate::write) fn written_breaks<'t>(w: &mut Writer<'_>, nodes: Arr<'t>) -> Vec<V<'t>> {
    let mut breaks = Vec::new();
    let mut pending: Vec<_> = nodes.iter().collect();
    while let Some(node) = pending.pop() {
        if matches!(kind(node), NodeKind::SoftBreak | NodeKind::HardBreak) {
            breaks.push(node);
        }
        pending.extend(written_slots(w, node).into_iter().flatten());
    }
    breaks
}

fn is_braced_comment(node: V<'_>) -> bool {
    kind(node) == NodeKind::Comment && s(node, "form") == Some("braced")
}

fn is_unseen(node: V<'_>) -> bool {
    is_braced_comment(node) || invisible_text(node) || empty_wrapper(node)
}

/// The text at the end of what `node` writes.
fn last_text<'a>(w: &mut Writer<'_>, node: V<'a>) -> Option<V<'a>> {
    if kind(node) == NodeKind::Text {
        return Some(node);
    }
    let last = content(w, node)?
        .iter()
        .rev()
        .find(|last| !is_unseen(*last))?;
    last_text(w, last)
}

/// The first node of `nodes` that the parser sees, out of the wrappers around it.
fn first_leaf<'a>(w: &mut Writer<'_>, nodes: impl Iterator<Item = V<'a>>) -> Option<V<'a>> {
    for node in nodes.filter(|node| !is_unseen(*node)) {
        let Some(inner) = content(w, node) else {
            return Some(node);
        };
        if let Some(leaf) = first_leaf(w, &mut inner.iter() as &mut dyn Iterator<Item = V<'a>>) {
            return Some(leaf);
        }
    }
    None
}

/// C2-I-089: behind an unfinished note the bracket parser admits a lone caret as literal content, so it stays bare for the
/// bare candidate. Where the opener takes a backslash, or the group reads back in no other form, the caret needs its own
/// (C2-W-125 case five).
pub(super) fn settle_caret_in_note<'t>(w: &mut Writer<'t>, node: N<'t>, before: Option<N<'t>>) {
    let Some(before) = before.filter(|n| is_lone_caret(node) && kind(*n) == NodeKind::Text) else {
        return;
    };
    let escapes = w.escapes_of(before);
    let Some(opener) = lone_caret_opener(node, Some(before)) else {
        if let Some(is_pending) = is_note_pending(text(before), escapes) {
            settle_pending_caret(w, node, is_pending);
        }
        return;
    };
    if w.notes.escaped_lone.contains(&id(node)) || escapes.iter().any(|&at| at >= opener) {
        w.notes.case_eight.remove(&id(node));
    } else {
        w.notes.case_eight.insert(id(node));
    }
}

/// Takes back only the bare caret that it gave itself: case eight can keep one behind an escaped closer.
fn settle_pending_caret<'t>(w: &mut Writer<'t>, node: N<'t>, is_pending: bool) {
    // C2-W-075: a collapsed reference spells its caret through its key, and one written as it was authored keeps it.
    let is_free = |w: &Writer<'t>| {
        !grammar::content_label(node)
            && w.recorded_raw(node)
                .is_none_or(|raw| raw.starts_with(grammar::NOTE_REF))
    };
    if !is_pending {
        if w.notes.pending.remove(&id(node)) {
            w.notes.case_eight.remove(&id(node));
        }
    } else if is_free(w) && w.notes.case_eight.insert(id(node)) {
        w.notes.pending.insert(id(node));
    }
}
