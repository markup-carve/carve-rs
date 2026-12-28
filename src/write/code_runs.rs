//! C2-W-112: code spans with nothing between them have no spelling, so the writer joins them and reports the later
//! ones. Beside that loss the texts of the block miss some of their escapes. A tree with the spans joined has no such
//! loss, so its write has them all. A line feed in a text is such a loss too, and a letter stands in for it.

use super::hidden_losses::is_written_slot;
use super::independent_losses::{ancestors, lost_node};
use super::inline::joins_next_code;
use super::node::{for_each_slot, has, kind, pointer, text};
use super::stray_code::{Written, unused_character};
use super::{
    Coalesced, Entry, Settings, finish_losses, for_each_owned_list_mut, for_each_owned_node_mut,
    in_document_order, write_value,
};
use crate::api::LayoutRecord;
use crate::ast::NodeKind;
use crate::ast::owned::{Children, Document, Node};
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};
use std::iter::Peekable;
use std::ops::Range;
use std::str::Chars;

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
    /// The paths of the attributes that the first span of a run takes over from the last one, with those of the last.
    moved: HashMap<String, String>,
    breaks: Option<Breaks>,
}

/// The line feeds in the values of texts and joined spans, with a letter in their place.
struct Breaks {
    letter: char,
    /// The value of each text by its path.
    texts: HashMap<String, String>,
    /// The paths of the values with one, and of the nodes above.
    hidden: HashSet<String>,
}

impl Breaks {
    fn of(doc: V<'_>, source: &str) -> Option<Self> {
        let mut texts = Vec::new();
        add_broken_texts(doc, "", &mut texts);
        let values = texts.iter().map(|(_, value)| *value);
        let sources: Vec<&str> = values.chain([source]).collect();
        let letter = unused_character(0xE100, &sources)?;
        let mut breaks = Self {
            letter,
            texts: HashMap::new(),
            hidden: HashSet::new(),
        };
        for (path, value) in texts {
            breaks.hide(&path);
            let value = value.replace('\n', &letter.to_string());
            breaks.texts.insert(path, value);
        }
        Some(breaks)
    }

    /// Notes that the write of the joined tree has no loss for the value at `path`, nor for a node above that ends with
    /// one of its lines.
    fn hide(&mut self, path: &str) {
        self.hidden.insert(format!("{path}/value"));
        for up in ancestors(path) {
            if !self.hidden.insert(up.to_string()) {
                break;
            }
        }
    }

    fn hides(&self, entry: &Entry) -> bool {
        let path = entry.path.as_deref();
        path.is_some_and(|path| self.hidden.contains(path))
    }

    /// `source` with the line feeds of `first`, the write without the letters, and with the escapes of both. `None`
    /// where the two differ in more than escapes.
    fn put_back(&self, first: &str, source: &str) -> Option<String> {
        let (mut first, mut second) = (first.chars().peekable(), source.chars().peekable());
        let mut merged = String::with_capacity(source.len());
        loop {
            let (is_escaped, held) = next_character(&mut first);
            let (is_escaped_too, c) = next_character(&mut second);
            if is_escaped || is_escaped_too {
                merged.push('\\');
            }
            match (held, c) {
                (None, None) => return Some(merged),
                (Some(held), Some(c)) if held == c => merged.push(c),
                (Some('\n'), Some(c)) if c == self.letter => {
                    merged.push('\n');
                    // The marks of the containers around the text.
                    let next = second.peek().copied();
                    while let Some(mark) =
                        first.next_if(|c| matches!(c, ' ' | '\t' | '>') && Some(*c) != next)
                    {
                        merged.push(mark);
                    }
                }
                _ => return None,
            }
        }
    }
}

/// Adds each text below `node` that holds a line feed, with its path.
fn add_broken_texts<'t>(node: V<'t>, path: &str, texts: &mut Vec<(String, &'t str)>) {
    for_each_slot(node, false, &mut |nodes, step, single| {
        for (at, child) in nodes.iter().enumerate() {
            let is_text = kind(child) == NodeKind::Text;
            if is_text && !text(child).contains('\n') {
                continue;
            }
            let below = if single {
                format!("{path}/{step}")
            } else {
                format!("{path}/{step}/{at}")
            };
            if is_text {
                texts.push((below, text(child)));
            } else {
                add_broken_texts(child, &below, texts);
            }
        }
    });
}

/// The next character of a source, and whether a backslash escapes it.
fn next_character(source: &mut Peekable<Chars<'_>>) -> (bool, Option<char>) {
    let c = source.next();
    let escaped = source.next_if(|next| c == Some('\\') && next.is_ascii_punctuation());
    (escaped.is_some(), escaped.or(c))
}

impl JoinedCode {
    /// The runs of `doc`, or `None` where it holds none. `with_breaks` puts a letter for each line feed of a run and of
    /// a text, and gives `None` where there is none. `first` is the write of `doc`.
    pub(super) fn of(doc: V<'_>, first: &Written, with_breaks: bool) -> Option<Self> {
        let mut joined = Self {
            lists: Vec::new(),
            paths: Coalesced {
                kept: HashMap::new(),
                offsets: HashMap::new(),
            },
            dropped: HashSet::new(),
            moved: HashMap::new(),
            breaks: with_breaks.then(|| Breaks::of(doc, &first.0)).flatten(),
        };
        joined.read(doc, "");
        match &joined.breaks {
            Some(breaks) => !breaks.hidden.is_empty(),
            None => !with_breaks && !joined.lists.is_empty(),
        }
        .then_some(joined)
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
        let letter = self.breaks.as_ref().map(|breaks| breaks.letter);
        let runs = runs_of(nodes, letter);
        if runs.is_empty() {
            return;
        }
        let mut dropped = HashSet::new();
        for Run { range, .. } in &runs {
            for field in ["attrs", "lang"] {
                let last = format!("{slot}/{}/{field}", range.end - 1);
                self.moved
                    .insert(format!("{slot}/{}/{field}", range.start), last);
            }
            if let Some(breaks) = &mut self.breaks {
                for at in range.clone() {
                    if nodes.get(at).is_some_and(|n| text(n).contains('\n')) {
                        breaks.hide(&format!("{slot}/{at}"));
                    }
                }
            }
            dropped.extend(range.clone().skip(1));
        }
        let kept = (0..nodes.len()).filter(|at| !dropped.contains(at));
        self.paths.kept.insert(slot.to_string(), kept.collect());
        self.dropped
            .extend(dropped.iter().map(|at| format!("{slot}/{at}")));
        self.lists.push((slot.to_string(), runs));
    }

    pub(crate) fn put_in_document(&self, doc: &mut Document) {
        if let Some(breaks) = self.breaks.as_ref().filter(|b| !b.texts.is_empty()) {
            for_each_owned_node_mut(doc, &mut |node, path| {
                if let Node::Text(text) = node
                    && let Some(value) = breaks.texts.get(path)
                {
                    text.value = value.as_str().into();
                }
                false
            });
        }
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
                    wrap.offset = self.offset_in(&wrap.path, wrap.offset);
                    wrap.path = self.paths.forward(&wrap.path);
                }
            }
        }
    }

    /// The place of the byte `offset` of the text at `path` in its changed value.
    fn offset_in(&self, path: &str, offset: usize) -> usize {
        let breaks = self.breaks.as_ref();
        let Some((letter, value)) = breaks.and_then(|b| Some((b.letter, b.texts.get(path)?)))
        else {
            return offset;
        };
        let (mut held, mut moved) = (0, 0);
        for c in value.chars() {
            if held >= offset {
                break;
            }
            held += if c == letter { 1 } else { c.len_utf8() };
            moved += c.len_utf8();
        }
        moved
    }

    /// The write of the JSON form of `doc` with the runs joined.
    pub(crate) fn write_json(&self, doc: V<'_>, settings: &Settings) -> Written {
        let mut joined = doc.to_value();
        for (path, value) in self.breaks.iter().flat_map(|breaks| &breaks.texts) {
            if let Some(text) = joined.pointer_mut(&format!("{path}/value")) {
                *text = value.as_str().into();
            }
        }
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

    /// The source and the losses of `doc`, whose joined tree is written as `written`. `first` is the write of `doc`.
    pub(super) fn with_losses(
        &self,
        doc: V<'_>,
        first: &Written,
        (mut source, mut entries): Written,
    ) -> Option<Written> {
        for entry in &mut entries {
            if let Some(path) = &mut entry.path {
                *path = self.moved_back(self.paths.remap(path));
            }
        }
        if let Some(breaks) = &self.breaks {
            source = breaks.put_back(&first.0, &source)?;
            // The write of the joined tree has none of the losses of the line feeds.
            let known: HashSet<_> = entries.iter().map(|entry| &entry.path).collect();
            let hidden = first
                .1
                .iter()
                .filter(|entry| breaks.hides(entry) && !known.contains(&entry.path));
            let hidden: Vec<_> = hidden.cloned().collect();
            entries.extend(hidden);
        }
        let dropped = self.dropped.iter();
        entries.extend(dropped.filter_map(|path| Some(lost_node(pointer(doc, path)?, path))));
        Some((source, in_document_order(doc, entries)))
    }

    /// `path` with the last span of a run for the first one, where it is that of its attributes.
    fn moved_back(&self, path: String) -> String {
        let ends = path.match_indices('/').map(|(end, _)| end).skip(1);
        let mut parts = ends
            .chain([path.len()])
            .filter_map(|end| path.split_at_checked(end));
        let moved = parts.find_map(|(at, rest)| Some(format!("{}{rest}", self.moved.get(at)?)));
        moved.unwrap_or(path)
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

/// The runs of at least two spans in `nodes` that are written as one span and have no other loss. `letter` stands for
/// each line feed in them, and without it a run with one is left out.
fn runs_of(nodes: Arr<'_>, letter: Option<char>) -> Vec<Run> {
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
        if end > from + 1 && is_joinable(nodes, from..end, letter.is_some()) {
            let spans = (from..end).filter_map(|at| nodes.get(at));
            let value: String = spans.map(text).collect();
            runs.push(Run {
                range: from..end,
                value: match letter {
                    Some(letter) => value.replace('\n', &letter.to_string()),
                    None => value,
                },
            });
        }
        from = end;
    }
    runs
}

/// Whether each span of `run` shows its value as it is, and only the last one has attributes.
fn is_joinable(nodes: Arr<'_>, run: Range<usize>, with_breaks: bool) -> bool {
    let last = run.end - 1;
    run.filter_map(|at| Some((at, nodes.get(at)?)))
        .all(|(at, node)| {
            let value = text(node);
            let is_bare = !has(node, "attrs") && !has(node, "lang");
            !value.is_empty()
                && !value.contains('\r')
                && (with_breaks || !value.contains('\n'))
                && (at == last || is_bare)
        })
}

fn join_owned(nodes: &mut Children, runs: &[Run]) {
    let mut kept = Children::with_capacity(nodes.len());
    let mut runs = runs.iter().peekable();
    for (at, node) in std::mem::take(nodes).into_iter().enumerate() {
        runs.next_if(|run| run.range.end <= at);
        let run = runs.peek().filter(|run| run.range.start < at);
        match (run, kept.last_mut(), node) {
            (Some(run), _, Node::Code(_)) if at + 1 < run.range.end => {}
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
