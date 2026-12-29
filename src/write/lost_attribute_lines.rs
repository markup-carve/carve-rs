//! C2-W-117: what the comparison of a group with its parse leaves out. A section has no spelling. An attribute line in
//! front of an empty line reads as text, so the paragraph it belongs to loses its attributes, and the comparison does
//! not reach it behind another lost block.

use super::Settings;
use super::blocks::following_attributes;
use super::entry::configure_extensions;
use super::independent_losses::{lost_field, lost_node};
use super::node::{has, is_inline_parent, kind, list, s};
use super::state::Writer;
use super::stray_code::Written;
use super::{Pool, in_document_order};
use crate::api::Entry;
use crate::ast::NodeKind;
use crate::view::V;
use std::collections::{HashMap, HashSet};

pub(super) const STRUCTURE: &str = "structure-unspellable";

/// A block of the written tree.
pub(super) struct Block<'t> {
    pub(super) node: V<'t>,
    pub(super) path: String,
    /// Whether the report of a lost block around it covers what is in it.
    pub(super) is_covered: bool,
}

/// The paths that `entries` name, and those of the lost nodes among them.
pub(super) struct Named<'e> {
    pub(super) all: HashSet<&'e str>,
    pub(super) lost: HashSet<&'e str>,
}

impl<'e> Named<'e> {
    pub(super) fn of(entries: &'e [Entry]) -> Self {
        let paths = |only_lost: bool| {
            let entries = entries.iter();
            let kept = entries.filter(move |entry| !only_lost || entry.code == STRUCTURE);
            kept.filter_map(|entry| entry.path.as_deref()).collect()
        };
        Self {
            all: paths(false),
            lost: paths(true),
        }
    }

    /// The fields that an attribute line holds, which `block` has and which no entry names.
    fn open_fields<'f>(&'f self, block: &'f Block<'_>) -> impl Iterator<Item = &'static str> + 'f {
        let is_open = !block.is_covered
            && kind(block.node) == NodeKind::Paragraph
            && !self.lost.contains(block.path.as_str());
        ["attrs", "lang"].into_iter().filter(move |field| {
            is_open
                && has(block.node, field)
                && !self
                    .all
                    .contains(format!("{}/{field}", block.path).as_str())
        })
    }

    /// The blocks below `doc` in the order of the source, without those in a caption or a table.
    pub(super) fn blocks_of<'t>(&self, doc: V<'t>) -> Vec<Block<'t>> {
        let mut found = Vec::new();
        let mut pending = vec![Block {
            node: doc,
            path: String::new(),
            is_covered: false,
        }];
        while let Some(block) = pending.pop() {
            let is_lost = self.lost.contains(block.path.as_str());
            let slot = slot_below(block.node, is_lost);
            let is_in_place = matches!(
                kind(block.node),
                NodeKind::Section | NodeKind::BlockExtension | NodeKind::Document
            );
            let is_covered = block.is_covered || (is_lost && !is_in_place);
            if let Some((slot, nodes)) = slot.and_then(|slot| Some((slot, list(block.node, slot)?)))
            {
                let path = &block.path;
                let below = nodes.iter().enumerate().map(|(at, node)| Block {
                    node,
                    path: format!("{path}/{slot}/{at}"),
                    is_covered,
                });
                let from = pending.len();
                pending.extend(below);
                if let Some(added) = pending.get_mut(from..) {
                    added.reverse();
                }
            }
            if kind(block.node) != NodeKind::Document {
                found.push(block);
            }
        }
        found
    }
}

/// The slot of `node` that holds the blocks of the source below it.
fn slot_below(node: V<'_>, is_lost: bool) -> Option<&'static str> {
    match kind(node) {
        NodeKind::Section => Some("children"),
        NodeKind::BlockExtension => is_lost.then_some("fallback"),
        NodeKind::Table | NodeKind::Include => None,
        _ if is_inline_parent(node) => None,
        _ => Some("children"),
    }
}

/// Whether [`Named::blocks_of`] can give a block that `is_wanted`. It needs no paths and no reports.
pub(super) fn may_hold_block(doc: V<'_>, is_wanted: impl Fn(V<'_>) -> bool) -> bool {
    let mut pending = vec![doc];
    while let Some(node) = pending.pop() {
        if is_wanted(node) {
            return true;
        }
        let below = slot_below(node, true).and_then(|slot| list(node, slot));
        pending.extend(below.into_iter().flatten());
    }
    false
}

/// The brace block of a line that holds only it behind the marks of the blocks around it.
fn attribute_line(line: &str) -> Option<&str> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    if !line.ends_with('}') {
        return None;
    }
    let is_start = |at: usize| {
        line.get(..at)
            .is_some_and(|before| before.is_empty() || before.ends_with([' ', '\t']))
    };
    let (at, _) = line.match_indices('{').find(|(at, _)| is_start(*at))?;
    let mut marks = line.get(..at)?.split_whitespace();
    marks.all(is_block_mark).then(|| line.get(at..))?
}

/// Whether `word` can be a mark of a quote, a list item, a description or a footnote.
fn is_block_mark(word: &str) -> bool {
    word.bytes().all(|byte| b">-*+:[]xX".contains(&byte))
        || word.ends_with(['.', ')'])
        || (word.starts_with("[^") && word.ends_with("]:"))
}

/// Whether the first line of `lines` that is no comment line is empty.
fn starts_empty(lines: &[&str]) -> bool {
    let content = |line: &&str| line.trim_start_matches([' ', '\t', '>']).to_string();
    let mut contents = lines.iter().map(content);
    let first = contents.find(|line| !line.starts_with("%%"));
    first.is_none_or(|line| line.trim_end_matches([' ', '\t', '\r']).is_empty())
}

/// The numbers of the `blocks` whose attribute line stands in front of an empty line of `source`.
fn in_front_of_empty(w: &Writer<'_>, blocks: &[Block<'_>], source: &str) -> HashSet<usize> {
    let lines: Vec<_> = source.split('\n').collect();
    let mut written: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, line) in lines.iter().enumerate() {
        if let Some(block) = attribute_line(line) {
            written.entry(block).or_default().push(at);
        }
    }
    // A line of a copied value can look like an attribute line.
    let mut hosts: HashMap<String, Vec<Option<usize>>> = HashMap::new();
    for (number, block) in blocks.iter().enumerate() {
        let own = following_attributes(w, Some(block.node));
        if !own.is_empty() {
            hosts.entry(own).or_default().push(Some(number));
        }
        let value = s(block.node, "value").unwrap_or_default();
        for line in value.split('\n').filter_map(attribute_line) {
            hosts.entry(line.to_string()).or_default().push(None);
        }
    }
    let mut found = HashSet::new();
    for (block, hosts) in hosts {
        // The lines are known where each block that ends with this one has its own.
        let places = written
            .get(block.as_str())
            .filter(|places| places.len() == hosts.len());
        for (place, host) in places.into_iter().flatten().zip(hosts) {
            let below = lines.get(place + 1..).unwrap_or_default();
            found.extend(host.filter(|_| starts_empty(below)));
        }
    }
    found
}

/// The reports of the attribute lines of `blocks` that read as text and that no entry names.
fn lost_lines(
    named: &Named<'_>,
    blocks: &[Block<'_>],
    settings: &Settings,
    source: &str,
) -> Vec<Entry> {
    let mut open = blocks.iter().flat_map(|block| named.open_fields(block));
    if open.next().is_none() {
        return Vec::new();
    }
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    configure_extensions(&mut w, settings);
    let in_front = in_front_of_empty(&w, blocks, source);
    let numbered = blocks.iter().enumerate();
    let lost = numbered.filter(|(number, _)| in_front.contains(number));
    lost.flat_map(|(_, block)| {
        let fields = named.open_fields(block);
        fields.map(|field| lost_field(block.node, &block.path, field))
    })
    .collect()
}

/// `written`, the write of `doc`, with a report for each section and for each attribute line that reads as text. No
/// source spells a section, and the write leaves out the report of one with losses below it.
pub(crate) fn with_lost_sections_and_lines(
    doc: V<'_>,
    settings: &Settings,
    (source, mut entries): Written,
) -> Written {
    let can_lose = |node: V<'_>| match kind(node) {
        NodeKind::Section => true,
        NodeKind::Paragraph => has(node, "attrs") || has(node, "lang"),
        _ => false,
    };
    if !may_hold_block(doc, can_lose) {
        return (source, entries);
    }
    let named = Named::of(&entries);
    let blocks = named.blocks_of(doc);
    let sections = blocks.iter().filter(|block| {
        kind(block.node) == NodeKind::Section
            && !block.is_covered
            && !named.lost.contains(block.path.as_str())
    });
    let mut lost: Vec<_> = sections
        .map(|block| lost_node(block.node, &block.path))
        .collect();
    lost.extend(lost_lines(&named, &blocks, settings, &source));
    if lost.is_empty() {
        return (source, entries);
    }
    entries.extend(lost);
    (source, in_document_order(doc, entries))
}
