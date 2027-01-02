//! C2-X-023, C2-W-006: an inline extension keeps its source form only where that form reads back at its place in the
//! output. A form that the content around it takes in is refused, and the group is written again with the fallback.

use super::groups::{group_source, write_group_rounds};
use super::inline::placed_form;
use super::node::{N, children, for_each_slot, id, s, span};
use super::pair_forms::settle_pair_forms;
use super::repair::SavedGroup;
use super::state::Writer;
use super::{GroupReads, extension};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

/// A group is written again at most this often to settle one source per block. After that one write settles the rest.
const MAX_ROUNDS: usize = 8;
/// The characters that the repeated writes of a short group may take in total.
const MAX_WRITTEN: usize = 32_768;

/// The rounds of the group at `from`, again for each inline source that does not open at its place.
pub(super) fn write_group_at_place<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    (first, reported): (bool, usize),
    reads: GroupReads<'_>,
) -> usize {
    w.pair_forms.start_group(reported);
    let unwritten = SavedGroup::unwritten(w);
    let (mut written, mut round) = (0, 0);
    loop {
        let at = write_group_rounds(w, doc, from, first, reported, reads);
        let losses = w.sp.losses.get(reported..).unwrap_or_default();
        // Without a loss the whole group reads back.
        if losses.is_empty() || losses.iter().any(|loss| loss.code == "writer-refused") {
            return at;
        }
        let group = children(doc).slice(from, at).unwrap_or_else(Arr::empty);
        let source = group_source(w, first && !w.blank_first);
        written += source.len();
        let closed = closed_sources(w, group, source, reads);
        if closed.is_empty() {
            settle_pair_forms(w, doc, (from, at), (first, reported), reads);
            return at;
        }
        let one_per_block = round < MAX_ROUNDS || written < MAX_WRITTEN;
        let mut settled = None;
        for place in closed {
            if !one_per_block || settled != Some(place.block) {
                w.sources.refused.insert(id(place.node));
                settled = Some(place.block);
            }
        }
        // The form of a pair depends on what the extensions in it write.
        w.below.kinds.clear();
        unwritten.clone().restore(w, reported, group);
        round += 1;
    }
}

/// An extension that the last write gave as its source form.
struct Placed<'t> {
    node: N<'t>,
    /// The block whose content holds it.
    block: usize,
}

/// A piece of the output that the tree gives as it is: the source form of an extension, or a text that can look like one.
struct Written<'t> {
    text: Cow<'t, str>,
    source: Option<Placed<'t>>,
    /// Whether the writer copies the piece, so that a form in it opens. In a text it takes a backslash.
    is_copied: bool,
}

impl Written<'_> {
    /// The first line of a source form. In a container the other lines stand behind its prefix.
    fn key(&self) -> Option<&str> {
        self.source.as_ref()?;
        self.text.split('\n').next()
    }
}

/// The inline sources of `group` that open nothing in `source`, or open with other content.
fn closed_sources<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    source: String,
    reads: GroupReads<'_>,
) -> Vec<Placed<'t>> {
    let mut written = Vec::new();
    for node in group {
        written_sources(w, node, (id(node), false), &mut written);
    }
    if written.iter().all(|piece| piece.source.is_none()) {
        return Vec::new();
    }
    let text = source.clone();
    let open = reads.read(w, source, |w, parsed| {
        let mut found = Vec::new();
        opened(parsed, &mut found);
        open_places(w, &written, &found, &text)
    });
    let placed = written.into_iter().filter_map(|piece| piece.source);
    let closed = placed.zip(open).filter(|(_, open)| !open);
    closed.map(|(place, _)| place).collect()
}

/// Whether each inline source of `group` opens at its place in `source`, the last write.
pub(super) fn opens_all_sources<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    source: String,
    reads: GroupReads<'_>,
) -> bool {
    closed_sources(w, group, source, reads).is_empty()
}

/// Adds the extensions below `node` that the last write gave as their source, and the texts beside them, in document
/// order.
fn written_sources<'t>(
    w: &Writer<'t>,
    node: N<'t>,
    (block, in_cell): (usize, bool),
    out: &mut Vec<Written<'t>>,
) {
    let k = kind(node);
    let literal = |text: Option<&'t str>, is_copied: bool| {
        let text = text.filter(|text| text.contains(':'))?;
        Some(Written {
            text: text.into(),
            source: None,
            is_copied,
        })
    };
    let qualified = matches!(k, NodeKind::InlineExtension | NodeKind::BlockExtension)
        && s(node, "name").is_some_and(|name| name.contains('.'));
    if k == NodeKind::InlineExtension && qualified && !w.sources.gives_fallback(node) {
        if let Some(form) = super::inline::source_form(node) {
            out.push(Written {
                text: placed_form(form, in_cell).into(),
                source: Some(Placed { node, block }),
                is_copied: true,
            });
        }
        return;
    }
    if k == NodeKind::BlockExtension && !w.sp.lost.contains(id(node)) {
        let body = node.get("source").and_then(|source| s(source, "body"));
        out.extend(literal(body, true));
        return;
    }
    out.extend(
        ["value", "raw", "href", "src"]
            .into_iter()
            .filter_map(|field| literal(s(node, field), field == "raw")),
    );
    let block = if is_text_block(k) { id(node) } else { block };
    let in_cell = in_cell || k == NodeKind::TableCell;
    let falls_back = qualified && super::node::has(node, "fallback");
    for_each_slot(node, true, &mut |nodes, slot, _| {
        if is_written(k, slot, falls_back) {
            for child in nodes {
                written_sources(w, child, (block, in_cell), out);
            }
        }
    });
}

/// Whether the source holds the slot `slot` of a node of `kind`. Of an include it holds the caption alone.
pub(super) fn is_written(kind: NodeKind, slot: &str, falls_back: bool) -> bool {
    match kind {
        NodeKind::Include => slot == "caption",
        _ => slot.starts_with("fallback") == falls_back && !slot.starts_with("metadata"),
    }
}

/// Adds the core inline extensions below `node`.
fn opened<'p>(node: V<'p>, out: &mut Vec<V<'p>>) {
    if kind(node) == NodeKind::InlineExtension {
        out.push(node);
    }
    for_each_slot(node, true, &mut |nodes, _, _| {
        for child in nodes {
            opened(child, out);
        }
    });
}

/// The keys of the source forms, by length: a form starts with a colon, so a text is searched only at its colons.
struct Keys<'k> {
    keys: HashSet<&'k str>,
    lengths: BTreeSet<usize>,
}

impl<'k> Keys<'k> {
    fn of(written: &'k [Written<'_>]) -> Self {
        let keys: HashSet<_> = written.iter().filter_map(Written::key).collect();
        let lengths = keys.iter().map(|key| key.len()).collect();
        Self { keys, lengths }
    }

    /// Calls `visit` with each key in `text` and its place.
    fn each_in(&self, text: &str, mut visit: impl FnMut(&'k str, usize)) {
        for (at, _) in text.match_indices(':') {
            let line = text.get(at..).and_then(|rest| rest.split('\n').next());
            let line = line.unwrap_or_default();
            for len in self.lengths.iter().take_while(|len| **len <= line.len()) {
                if let Some(key) = line.get(..*len).and_then(|start| self.keys.get(start)) {
                    visit(key, at);
                }
            }
        }
    }
}

/// Whether each source form in `written` opens in `text`, whose parse holds the extensions `found`.
fn open_places(w: &Writer<'_>, written: &[Written<'_>], found: &[V<'_>], text: &str) -> Vec<bool> {
    let keys = Keys::of(written);
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    keys.each_in(text, |key, at| places.entry(key).or_default().push(at));
    // The number of each form among the occurrences of its key, and among those that the writer copies.
    let mut seen: HashMap<&str, (usize, usize)> = HashMap::new();
    let mut numbers = Vec::new();
    for piece in written {
        if let Some(key) = piece.key() {
            numbers.push((piece, key, seen.get(key).copied().unwrap_or_default()));
        }
        keys.each_in(&piece.text, |key, _| {
            let (all, copied) = seen.entry(key).or_default();
            *all += 1;
            *copied += usize::from(piece.is_copied);
        });
    }
    let starts = found
        .iter()
        .filter_map(|read| Some((span(*read)?.0, *read)));
    let starts: HashMap<usize, V<'_>> = starts.collect();
    let is_open = |at: &usize| starts.contains_key(at);
    let open: HashMap<&str, Vec<usize>> = (places.iter())
        .map(|(key, at)| (*key, at.iter().copied().filter(is_open).collect()))
        .collect();
    let holds = |piece: &Written<'_>, at: usize| {
        let source = piece.source.as_ref().zip(starts.get(&at));
        source.is_some_and(|(place, read)| extension::holds_source_content(w, place.node, *read))
    };
    let opens = |(piece, key, (number, copied)): (&Written<'_>, &str, (usize, usize))| {
        let at = places.get(key).map_or(&[][..], Vec::as_slice);
        let place = if seen.get(key).is_some_and(|(all, _)| *all == at.len()) {
            at.get(number)
        } else {
            // A text has the form too, so its place is not known. It is refused where fewer open than were copied.
            open.get(key).and_then(|at| at.get(copied))
        };
        place.is_some_and(|at| holds(piece, *at))
    };
    numbers.into_iter().map(opens).collect()
}

/// Whether the content of a node of `kind` settles on its own.
fn is_text_block(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Paragraph
            | NodeKind::Heading
            | NodeKind::DefinitionTerm
            | NodeKind::CellParagraph
            | NodeKind::Line
    )
}
