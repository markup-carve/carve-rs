//! Where a write reports losses: whole nodes, and fields of a node. Only what stands there can be lost.

use crate::api::Entry;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::node::{list, pointer, s, ty};
use crate::write::note_pairs::writes_fallback;
use std::collections::HashSet;

#[derive(Debug, Default)]
pub(in crate::write) struct Losses {
    /// The addresses of the nodes.
    nodes: AddrSet<usize>,
    /// The fields of each node, by their path in it.
    fields: AddrMap<usize, HashSet<String>>,
}

impl Losses {
    pub(in crate::write) fn of(doc: V<'_>, entries: &[Entry]) -> Self {
        let mut losses = Self::default();
        for path in entries.iter().filter_map(|entry| entry.path.as_deref()) {
            let (host, field) = host_at(doc, path);
            if !field.is_empty() {
                let fields = losses.fields.entry(host.addr()).or_default();
                fields.insert(field.to_string());
            } else if ty(host) != "document" {
                // A loss of the whole document tells nothing about one slot.
                losses.nodes.insert(host.addr());
            }
        }
        losses
    }

    pub(in crate::write) fn has(&self, node: V<'_>) -> bool {
        self.nodes.contains(&node.addr())
    }

    pub(in crate::write) fn has_field(&self, node: V<'_>, field: &str) -> bool {
        let fields = self.fields.get(&node.addr());
        fields.is_some_and(|fields| fields.contains(field))
    }

    /// The only slot of `node` that is written: an extension that has no source gives way to its fallback (C2-A-175,
    /// C2-X-023).
    pub(in crate::write) fn only_slot(&self, node: V<'_>) -> Option<&'static str> {
        let is_fallback = match ty(node) {
            "block_extension" => node.get("source").is_none() || self.has(node),
            "inline_extension" => {
                let is_qualified = s(node, "name").is_some_and(|name| name.contains('.'));
                writes_fallback(node) || (is_qualified && self.has(node))
            }
            _ => false,
        };
        let slot = list(node, "fallback").map_or("children", |_| "fallback");
        is_fallback.then_some(slot)
    }
}

/// The nearest node of `path` with the rest of the path behind it.
fn host_at<'t, 'p>(doc: V<'t>, path: &'p str) -> (V<'t>, &'p str) {
    let mut end = path.len();
    loop {
        let (host, rest) = path.split_at(end);
        if let Some(node) = pointer(doc, host).filter(|node| s(*node, "type").is_some()) {
            return (node, rest.trim_start_matches('/'));
        }
        let Some(before) = host.rfind('/') else {
            return (doc, path.trim_start_matches('/'));
        };
        end = before;
    }
}

/// Whether `node` reads as nothing: the texts around it are one run.
pub(super) fn shows_nothing(node: V<'_>) -> bool {
    if ty(node) == "comment" {
        return true;
    }
    list(node, "children").is_some_and(Arr::is_empty)
        && node.get("source").is_none()
        && list(node, "fallback").is_none_or(Arr::is_empty)
}

/// Whether the writer can spell each slot of a node of the type `ty` as its children.
pub(super) fn is_flattened(ty: &str) -> bool {
    matches!(ty, "ruby" | "ruby_pair") || ty.ends_with("_extension")
}

/// What holds a node. In a cell and in a caption, the writer spells the slots of a block as its text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Host {
    Block,
    Caption,
    Cell,
}

impl Host {
    /// What holds the nodes in a node of the type `ty` that stands in this one.
    pub(super) fn below(self, ty: &str) -> Self {
        match ty {
            "table_cell" => Self::Cell,
            "caption" if self == Self::Block => Self::Caption,
            _ => self,
        }
    }
}

/// The characters before and behind a spelling. There is none where its text or its line ends, or where it is not known.
pub(super) type Beside = (Option<char>, Option<char>);

/// What stands beside `spelling` in the values `lost`, one on each line.
pub(super) fn beside_each(lost: &str, spelling: &str) -> HashSet<Beside> {
    let found = lost.match_indices(spelling);
    found
        .map(|(at, _)| beside_on_line(lost, at, at + spelling.len()))
        .collect()
}

/// What stands beside `start` to `end` on its line of `text`, without what [`super::unescaped`] drops. A private-use character
/// can stand for a mark while `stray_code` tries one.
pub(super) fn beside_on_line(text: &str, start: usize, end: usize) -> Beside {
    let is_shown = |c: &char| *c == '\n' || (*c != '\\' && !c.is_whitespace());
    let before = text
        .get(..start)
        .and_then(|text| text.chars().rev().find(is_shown));
    let behind = text.get(end..).and_then(|text| text.chars().find(is_shown));
    let is_known = |c: &char| !matches!(c, '\n' | '\u{E000}'..='\u{F8FF}');
    (before.filter(is_known), behind.filter(is_known))
}
