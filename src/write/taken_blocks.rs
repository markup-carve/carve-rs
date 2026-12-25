//! C2-W-117, C2-W-124: the blocks that a verbatim span over a blank line takes in, as a fence in it does. The write
//! without the spans tells where each block stands, since its source has the same lines but those of the spans.

use super::independent_losses::{ancestors, node_key};
use super::inline::is_inline_node;
use super::node::{children, kind, pointer, pos_field, ty};
use crate::ast::NodeKind;
use crate::view::V;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What the source gives of the blocks beside the spans, by path.
#[derive(Default)]
pub(super) struct BlockReadback<'t> {
    /// The blocks that hold no block and read back as they do without the spans.
    pub(super) held: HashSet<String>,
    /// The nodes above them.
    pub(super) above: HashSet<String>,
    /// The highest nodes of which no block reads back.
    pub(super) taken: BTreeMap<String, V<'t>>,
}

/// A source and its tree.
pub(super) struct Readback<'r> {
    pub(super) source: &'r str,
    pub(super) tree: V<'r>,
}

/// Compares the blocks of `doc` in `written` with those in `control`, the write with a word in the place of each of the
/// `spans`, which loses the nodes at the paths `lost`. A span whose value is one of the losses `named` can be written on
/// one line. A source with other lines tells nothing.
pub(super) fn read_blocks<'t>(
    doc: V<'t>,
    written: &Readback<'_>,
    control: &Readback<'_>,
    spans: &BTreeMap<String, usize>,
    lost: &HashSet<String>,
    named: &HashSet<&str>,
) -> BlockReadback<'t> {
    let added = line_feeds(written.source).checked_sub(line_feeds(control.source));
    let one_line: HashSet<_> = spans
        .keys()
        .filter(|path| is_on_one_line(doc, path))
        .collect();
    let is_apart = |path: &String| one_line.contains(path);
    let is_joined =
        |path: &String| is_apart(path) || named.contains(format!("{path}/value").as_str());
    let tells = |lines: &HashMap<String, usize>| lines.get("").copied() == added;
    let lines = Some(added_lines(spans, is_apart))
        .filter(&tells)
        .or_else(|| Some(added_lines(spans, is_joined)).filter(&tells));
    let Some(lines) = lines else {
        return BlockReadback::default();
    };
    let mut blocks = HashMap::new();
    collect(written.tree, &mut blocks);
    let mut walk = Walk {
        blocks,
        lines,
        lost,
        added: 0,
        found: BlockReadback::default(),
    };
    walk.visit(doc, Some(control.tree), "");
    walk.found
}

/// Whether the node at `path` stands in a title or a table cell, whose source is one line.
fn is_on_one_line(doc: V<'_>, path: &str) -> bool {
    let is_cell = |at: &str| pointer(doc, at).is_some_and(|node| kind(node) == NodeKind::TableCell);
    path.contains("/title/") || ancestors(path).any(is_cell)
}

pub(super) fn line_feeds(text: &str) -> usize {
    text.bytes().filter(|byte| *byte == b'\n').count()
}

/// The lines that the `spans` add to each node above one of them, by path. One that `is_joined` adds none.
fn added_lines(
    spans: &BTreeMap<String, usize>,
    is_joined: impl Fn(&String) -> bool,
) -> HashMap<String, usize> {
    let mut lines = HashMap::from([(String::new(), 0)]);
    for (path, added) in spans {
        let added = if is_joined(path) { 0 } else { *added };
        for above in ancestors(path) {
            *lines.entry(above.to_string()).or_default() += added;
        }
    }
    lines
}

/// The children of `node` that are blocks. A table counts as a block that holds none.
fn child_blocks(node: V<'_>) -> Vec<V<'_>> {
    if kind(node) == NodeKind::Table {
        return Vec::new();
    }
    let blocks: Vec<_> = children(node).iter().collect();
    if blocks.iter().all(|child| is_inline_node(kind(*child))) {
        return Vec::new();
    }
    blocks
}

/// The blocks of a read-back by type and first line. No two blocks of one type that hold no block start on one line.
fn collect<'r>(node: V<'r>, blocks: &mut HashMap<(&'r str, i64), V<'r>>) {
    let children = child_blocks(node);
    if let (true, Some(line)) = (children.is_empty(), pos_field(node, "startLine")) {
        blocks.insert((ty(node), line), node);
    }
    for child in children {
        collect(child, blocks);
    }
}

struct Walk<'a, 'r, 't> {
    blocks: HashMap<(&'r str, i64), V<'r>>,
    lines: HashMap<String, usize>,
    lost: &'a HashSet<String>,
    /// The lines that the spans before the current block add.
    added: usize,
    found: BlockReadback<'t>,
}

impl<'t> Walk<'_, '_, 't> {
    /// Whether no block of `node`, which reads back as `read` without the spans, reads back.
    fn visit(&mut self, node: V<'t>, read: Option<V<'_>>, path: &str) -> bool {
        let blocks = child_blocks(node);
        if blocks.is_empty() {
            return self.visit_block(node, read, path);
        }
        let steps: Vec<_> = (0..blocks.len())
            .map(|at| format!("{path}/children/{at}"))
            .collect();
        let parts = self.parts(&steps, read);
        let before = self.added;
        let mut gone = Vec::new();
        for ((step, child), part) in steps.iter().zip(&blocks).zip(parts) {
            let part = part.filter(|part| ty(*part) == ty(*child));
            if self.visit(*child, part, step) {
                gone.push((step.clone(), *child));
            }
        }
        // The caption of a block stands behind its children.
        self.added = before + self.lines.get(path).copied().unwrap_or(0);
        if gone.len() == blocks.len() {
            return true;
        }
        let found = &mut self.found;
        if (steps.iter()).any(|step| found.held.contains(step) || found.above.contains(step)) {
            found.above.insert(path.to_string());
        }
        found.taken.extend(gone);
        false
    }

    /// The node that the child at each of `steps` reads back as without the spans, where that write tells.
    fn parts<'c>(&self, steps: &[String], read: Option<V<'c>>) -> Vec<Option<V<'c>>> {
        let parts = read.map(child_blocks).unwrap_or_default();
        let standing = steps.iter().filter(|step| !self.lost.contains(*step));
        if standing.count() != parts.len() {
            return vec![None; steps.len()];
        }
        let mut parts = parts.into_iter();
        let part = |step: &String| (!self.lost.contains(step)).then(|| parts.next()).flatten();
        steps.iter().map(part).collect()
    }

    fn visit_block(&mut self, node: V<'t>, read: Option<V<'_>>, path: &str) -> bool {
        let before = i64::try_from(self.added).unwrap_or(i64::MAX);
        let own = self.lines.get(path).copied();
        self.added += own.unwrap_or(0);
        let line = read.and_then(|read| pos_field(read, "startLine"));
        let (Some(read), Some(line), None) = (read, line, own) else {
            return false;
        };
        let block = self.blocks.get(&(ty(node), line.saturating_add(before)));
        let held = block.is_some_and(|block| node_key(*block, false) == node_key(read, false));
        if held {
            self.found.held.insert(path.to_string());
        }
        !held
    }
}
