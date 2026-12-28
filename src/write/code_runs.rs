//! C2-W-112: code spans with nothing between them have no spelling, so the writer joins them and reports the later
//! ones. Beside that loss the texts of the block miss some of their escapes. A tree with the spans joined has no such
//! loss, so its write has them all.

use super::hidden_losses::is_written_slot;
use super::independent_losses::lost_node;
use super::inline::joins_next_code;
use super::node::{for_each_slot, has, kind, pointer, text};
use super::stray_code::Written;
use super::{
    Coalesced, Settings, finish_losses, for_each_owned_list_mut, in_document_order, write_value,
};
use crate::api::LayoutRecord;
use crate::ast::NodeKind;
use crate::ast::owned::{Children, Document, Node};
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// Spans that are written as one, by their places in the list, with their joined value.
struct Run {
    range: Range<usize>,
    value: String,
}

/// The runs of code spans of a tree, by the path of their list. A write of the tree with one span for each run gives
/// the escapes that its loss hides.
pub(crate) struct JoinedCode {
    lists: Vec<(String, Vec<Run>)>,
    paths: Coalesced,
    /// The paths of the spans behind the first one of each run.
    dropped: HashSet<String>,
    /// The paths of the attributes that the first span of a run takes over from the last one.
    moved: HashSet<String>,
}

impl JoinedCode {
    /// The runs of `doc`, or `None` where it holds none.
    pub(super) fn of(doc: V<'_>) -> Option<Self> {
        let mut joined = Self {
            lists: Vec::new(),
            paths: Coalesced {
                kept: HashMap::new(),
                offsets: HashMap::new(),
            },
            dropped: HashSet::new(),
            moved: HashSet::new(),
        };
        joined.read(doc, "");
        (!joined.lists.is_empty()).then_some(joined)
    }

    fn read(&mut self, node: V<'_>, path: &str) {
        for_each_slot(node, false, &mut |nodes, step, single| {
            if !is_spelled_slot(node, step, false) {
                return;
            }
            let slot = format!("{path}/{step}");
            if single {
                nodes.iter().for_each(|child| self.read(child, &slot));
                return;
            }
            self.add(nodes, &slot);
            for (at, child) in nodes.iter().enumerate() {
                if !matches!(kind(child), NodeKind::Text | NodeKind::Code) {
                    self.read(child, &format!("{slot}/{at}"));
                }
            }
        });
    }

    fn add(&mut self, nodes: Arr<'_>, slot: &str) {
        let runs = runs_of(nodes);
        if runs.is_empty() {
            return;
        }
        let mut dropped = HashSet::new();
        for Run { range, .. } in &runs {
            self.moved.insert(format!("{slot}/{}/attrs", range.start));
            self.moved.insert(format!("{slot}/{}/lang", range.start));
            dropped.extend(range.clone().skip(1));
        }
        let kept = (0..nodes.len()).filter(|at| !dropped.contains(at));
        self.paths.kept.insert(slot.to_string(), kept.collect());
        self.dropped
            .extend(dropped.iter().map(|at| format!("{slot}/{at}")));
        self.lists.push((slot.to_string(), runs));
    }

    pub(crate) fn put_in_document(&self, doc: &mut Document) {
        let lists: HashMap<&str, &[Run]> = self
            .lists
            .iter()
            .map(|(path, runs)| (path.as_str(), runs.as_slice()))
            .collect();
        for_each_owned_list_mut(doc, &mut |nodes, path| {
            if let Some(runs) = lists.get(path) {
                join_owned(nodes, runs);
            }
        });
    }

    /// Moves the entries of a layout record to the nodes of the joined tree.
    pub(crate) fn put_in_layout(&self, layout: &mut LayoutRecord) {
        layout
            .nodes
            .retain(|node| !self.dropped.contains(&node.path));
        for node in &mut layout.nodes {
            node.path = self.paths.forward(&node.path);
            if let Some(wraps) = &mut node.wraps {
                wraps.retain(|wrap| !self.dropped.contains(&wrap.path));
                for wrap in wraps {
                    wrap.path = self.paths.forward(&wrap.path);
                }
            }
        }
    }

    /// The write of the JSON form of `doc` with the runs joined.
    pub(crate) fn write_json(&self, doc: V<'_>, settings: &Settings) -> Written {
        let mut joined = doc.to_value();
        // The lists in a list follow it, and their paths count the spans that go.
        for (path, runs) in self.lists.iter().rev() {
            let Some(nodes) = joined.pointer_mut(path).and_then(|n| n.as_array_mut()) else {
                continue;
            };
            for Run { range, value } in runs.iter().rev() {
                let last = nodes.drain(range.start + 1..range.end).next_back();
                let first = nodes.get_mut(range.start).and_then(|n| n.as_object_mut());
                let Some((first, last)) = first.zip(last) else {
                    continue;
                };
                first.insert("value".into(), value.as_str().into());
                for field in ["attrs", "lang"] {
                    if let Some(last) = last.get(field) {
                        first.insert(field.into(), last.clone());
                    }
                }
            }
        }
        let first = write_value(&joined, settings);
        finish_losses(V::Json(&joined), settings, first, |escaped| {
            Some(escaped.write_json(joined.clone(), settings))
        })
    }

    /// The losses of `doc`, whose joined tree is written with the losses in `written`.
    pub(super) fn with_losses(&self, doc: V<'_>, (source, mut entries): Written) -> Written {
        for entry in &mut entries {
            if let Some(path) = &mut entry.path {
                *path = self.paths.remap(path);
            }
        }
        // The attributes of a dropped span are part of its loss.
        entries.retain(|entry| {
            let path = entry.path.as_deref().unwrap_or_default();
            let mut ends = path.match_indices('/').map(|(end, _)| end);
            let is_moved = |end: usize| path.get(..end).is_some_and(|at| self.moved.contains(at));
            !self.moved.contains(path) && !ends.any(is_moved)
        });
        let dropped = self.dropped.iter();
        entries.extend(dropped.filter_map(|path| Some(lost_node(pointer(doc, path)?, path))));
        (source, in_document_order(doc, entries))
    }
}

/// Whether the writer spells the slot `step` of `node`: an extension has its source, else its fallback, else its
/// children. A lost one has no source.
pub(super) fn is_spelled_slot(node: V<'_>, step: &str, is_lost: bool) -> bool {
    match kind(node) {
        NodeKind::InlineExtension | NodeKind::BlockExtension => {
            let own = if has(node, "fallback") {
                "fallback"
            } else {
                "children"
            };
            step == own && (is_lost || !has(node, "source"))
        }
        _ => is_written_slot(node, step),
    }
}

/// The runs of at least two spans in `nodes` that are written as one span and have no other loss.
fn runs_of(nodes: Arr<'_>) -> Vec<Run> {
    let joins = |at: usize| {
        let pair = nodes.get(at).zip(nodes.get(at + 1));
        pair.is_some_and(|(node, next)| joins_next_code(&[node, next], 0))
    };
    let mut runs = Vec::new();
    let mut from = 0;
    while from < nodes.len() {
        let mut end = from + 1;
        while joins(end - 1) {
            end += 1;
        }
        if end > from + 1 && is_joinable(nodes, from..end) {
            let spans = (from..end).filter_map(|at| nodes.get(at));
            runs.push(Run {
                range: from..end,
                value: spans.map(text).collect(),
            });
        }
        from = end;
    }
    runs
}

/// Whether each span of `run` shows its value as it is, and only the last one has attributes.
fn is_joinable(nodes: Arr<'_>, run: Range<usize>) -> bool {
    let last = run.end - 1;
    run.filter_map(|at| Some((at, nodes.get(at)?)))
        .all(|(at, node)| {
            let value = text(node);
            let is_bare = !has(node, "attrs") && !has(node, "lang");
            !value.is_empty() && !value.contains(['\r', '\n']) && (at == last || is_bare)
        })
}

fn join_owned(nodes: &mut Children, runs: &[Run]) {
    let mut kept = Children::with_capacity(nodes.len());
    let mut runs = runs.iter().peekable();
    for (at, node) in std::mem::take(nodes).into_iter().enumerate() {
        runs.next_if(|run| run.range.end <= at);
        let run = runs.peek().filter(|run| run.range.start < at);
        match (run, kept.last_mut(), node) {
            (Some(run), Some(Node::Code(first)), Node::Code(span)) => {
                first.value = run.value.as_str().into();
                first.attrs = span.attrs;
                first.lang = span.lang;
            }
            (_, _, node) => kept.push(node),
        }
    }
    *nodes = kept;
}
