//! The spellings a written map takes from the write of the level above (carve-rs#5718).

use super::super::super::node::{N, children, id, is_inline_parent};
use super::super::super::state::Writer;
use super::MAP_DEPTH;
use crate::hash::{AddrMap, AddrSet};

pub(super) type SavedSpellings = (Option<AddrMap<(usize, u32), String>>, AddrSet<usize>);

/// Starts recording the spellings of the nodes a map of `nodes` from `depth` visits.
pub(super) fn record_spellings(
    w: &mut Writer<'_>,
    nodes: &[N<'_>],
    depth: usize,
) -> SavedSpellings {
    let outer = w.inline_spellings.replace(AddrMap::default());
    let outer_ids = std::mem::replace(&mut w.spelling_ids, visited_ids(nodes, depth));
    (outer, outer_ids)
}

pub(super) fn end_spellings(w: &mut Writer<'_>, (outer, outer_ids): SavedSpellings) {
    w.inline_spellings = outer;
    w.spelling_ids = outer_ids;
}

/// The first offset in `at..to` where `content` holds `spelled`. A spelling mostly starts within a few bytes of
/// `at`, and building a substring searcher costs the length of the spelling, so those offsets are tried first.
pub(super) fn find_spelled(
    content: &str,
    (at, to): (usize, usize),
    spelled: &str,
) -> Option<usize> {
    let rest = content.get(at..to)?;
    let near = (0..=rest.len().min(8))
        .filter(|&k| rest.is_char_boundary(k))
        .find(|&k| rest[k..].starts_with(spelled));
    near.or_else(|| rest.find(spelled)).map(|p| p + at)
}

/// The nodes a map from `depth` visits: only their spellings are recorded, so the record holds at most
/// `MAP_DEPTH` copies of the paragraph.
fn visited_ids(nodes: &[N<'_>], depth: usize) -> AddrSet<usize> {
    let mut ids = AddrSet::default();
    let mut pending: Vec<(N<'_>, usize)> = nodes.iter().map(|&n| (n, depth)).collect();
    while let Some((n, at)) = pending.pop() {
        ids.insert(id(n));
        if at < MAP_DEPTH && is_inline_parent(n) {
            pending.extend(children(n).iter().map(|kid| (kid, at + 1)));
        }
    }
    ids
}

/// Maps `nodes` and their descendants. Each node is written once: a level takes its spelling from the write of the
/// level above (carve-rs#5718: rewriting each subtree per level cost nesting depth times its size).
#[cfg(test)]
pub(in crate::write::check) fn map_written<'t>(
    w: &mut Writer<'t>,
    owner: N<'t>,
    nodes: &[N<'t>],
    content: &str,
    range: (usize, usize),
    at_level: (u32, usize),
    out: &mut super::WrittenMap<'t>,
) {
    let saved = record_spellings(w, nodes, at_level.1);
    super::map_level(
        w,
        owner,
        nodes,
        content,
        range,
        (at_level.0, at_level.1, false),
        out,
    );
    end_spellings(w, saved);
}
