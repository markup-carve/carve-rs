//! Which marks of the texts in a source take a backslash, so that the nodes of the tree beside them stay.

use super::places::open_ranges;
use super::{Range, V, ty};
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    /// A node without children, as an image.
    Leaf,
    /// A link that refers to a definition, whose label no node holds.
    Reference,
    Host,
}

/// A node of a source, in document order.
#[derive(Debug, Clone)]
pub(super) struct Spot {
    kind: Kind,
    /// The index of the node above.
    above: usize,
    range: Option<Range>,
    /// Where the first node of its slot starts.
    slot_start: Option<usize>,
}

impl Spot {
    pub(super) fn new(
        node: V<'_>,
        above: usize,
        range: Option<Range>,
        slot_start: Option<usize>,
    ) -> Self {
        let kind = match ty(node) {
            "text" => Kind::Text,
            "link" if node.get("key").is_some() => Kind::Reference,
            _ => Kind::Leaf,
        };
        Self {
            kind,
            above,
            range,
            slot_start,
        }
    }

    pub(super) fn holds_nodes(&mut self) {
        if self.kind == Kind::Leaf {
            self.kind = Kind::Host;
        }
    }
}

/// The range of a text. In brackets of the tree, an escape of one of its brackets needs one of the other.
struct TextRange {
    from: usize,
    to: usize,
    is_bracketed: bool,
}

/// The texts among `spots`, those of the `live` nodes without children, and the labels of the `live` references. None of
/// them overlap.
fn text_ranges(source: &str, spots: &[Spot], live: &HashSet<usize>) -> Vec<TextRange> {
    let mut bracketed: Vec<bool> = Vec::with_capacity(spots.len());
    let mut texts = Vec::new();
    for (at, spot) in spots.iter().enumerate() {
        let before = spot.slot_start.and_then(|start| start.checked_sub(1));
        let opens = before.and_then(|before| source.as_bytes().get(before)) == Some(&b'[');
        let is_bracketed = bracketed.get(spot.above).copied().unwrap_or_default()
            || (opens && !live.contains(&spot.above));
        bracketed.push(is_bracketed);
        let Some((from, to)) = spot.range else {
            continue;
        };
        let from = match spot.kind {
            Kind::Text => Some(from),
            Kind::Leaf => live.contains(&at).then_some(from),
            Kind::Reference if live.contains(&at) => {
                let label = source.get(from..to).and_then(|link| link.rfind("]["));
                label.map(|label| from + label + 1)
            }
            Kind::Reference | Kind::Host => None,
        };
        texts.extend(from.map(|from| TextRange {
            from,
            to,
            is_bracketed,
        }));
    }
    texts.sort_by_key(|text| text.from);
    // A text of a joined row has only the range of its table (C2-A-158).
    texts.dedup_by(|next, text| {
        let is_inside = next.from < text.to;
        if is_inside {
            text.to = text.to.max(next.to);
        }
        is_inside
    });
    texts
}

/// The paragraphs of `source` that hold one of `starts`.
fn paragraphs(source: &str, starts: BTreeSet<usize>) -> Vec<Range> {
    let mut found = Vec::new();
    let mut end = 0;
    for at in starts {
        if at < end {
            continue;
        }
        let before = source.get(end..at).unwrap_or_default();
        let start = end + before.rfind("\n\n").unwrap_or_default();
        let behind = source.get(at..).unwrap_or_default();
        end = behind.find("\n\n").map_or(source.len(), |next| at + next);
        found.push((start, end));
    }
    found
}

/// Each opener outside code that a text holds, in the paragraphs of `source` that hold `starts`. The openers of the nodes
/// `spots` stay, but for those of the `live` ones.
pub(super) fn text_openers(
    source: &str,
    spots: &[Spot],
    live: &HashSet<usize>,
    starts: BTreeSet<usize>,
) -> BTreeSet<usize> {
    let mut texts = text_ranges(source, spots, live).into_iter().peekable();
    let mut places = BTreeSet::new();
    let ranges = paragraphs(source, starts)
        .into_iter()
        .flat_map(|range| open_ranges(source, range));
    for ((from, to), _) in ranges {
        let bytes = source.as_bytes().get(from..to).unwrap_or_default();
        let mut is_escaped = false;
        for (at, byte) in (from..).zip(bytes) {
            if !is_escaped && matches!(byte, b'[' | b']' | b'{' | b'<') {
                while texts.next_if(|text| text.to <= at).is_some() {}
                let is_text =
                    |text: &TextRange| text.from <= at && (text.is_bracketed || *byte != b']');
                if texts.peek().is_some_and(is_text) {
                    places.insert(at);
                }
            }
            is_escaped = !is_escaped && *byte == b'\\';
        }
    }
    places
}
