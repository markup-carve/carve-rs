//! C2-W-117, C2-W-124: the blocks that a verbatim span over a blank line takes in, as a fence in it does. The write
//! without the spans tells where each block stands, since its source has the same lines but those of the spans.

use super::code_value::join_blank_lines;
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
    broken: &BTreeMap<String, usize>,
) -> BlockReadback<'t> {
    // Text at the start can take other blank lines.
    let start = blank_start(written.source) - blank_start(control.source);
    let added = signed(line_feeds(written.source)) - signed(line_feeds(control.source)) - start;
    let one_line: HashSet<_> = spans
        .keys()
        .filter(|path| is_on_one_line(doc, path))
        .collect();
    let is_apart = |path: &String| one_line.contains(path);
    let is_joined =
        |path: &String| is_apart(path) || named.contains(format!("{path}/value").as_str());
    let tells =
        |lines: &HashMap<String, usize>| lines.get("").is_some_and(|all| signed(*all) == added);
    let lines = Some(added_lines(spans, is_apart))
        .filter(tells)
        .or_else(|| Some(added_lines(spans, is_joined)).filter(tells))
        .or_else(|| {
            let mut spans = spans.clone();
            spans.extend(broken.clone());
            Some(added_lines(&spans, |path| is_on_one_line(doc, path))).filter(tells)
        });
    let Some(lines) = lines else {
        return BlockReadback::default();
    };
    let mut walk = Walk {
        blocks: HashMap::new(),
        lines,
        lost,
        added: start,
        found: BlockReadback::default(),
    };
    walk.collect(written.tree);
    walk.visit(doc, Some(control.tree), "");
    walk.found
}

/// Whether the source of the node at `path` has no line of its own: in a title, a table cell or an unwritten caption.
fn is_on_one_line(doc: V<'_>, path: &str) -> bool {
    let is_cell = |at: &str| pointer(doc, at).is_some_and(|node| kind(node) == NodeKind::TableCell);
    path.contains("/title/") || path.contains("/short/") || ancestors(path).any(is_cell)
}

fn signed(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn blank_start(source: &str) -> i64 {
    signed(source.bytes().take_while(|byte| *byte == b'\n').count())
}

/// The line feeds of the verbatim spans that are `named` as lost, which the write without the spans can have on one
/// line.
pub(super) fn broken_spans(doc: V<'_>, named: &HashSet<&str>) -> BTreeMap<String, usize> {
    let lines = |path: &&str| {
        let path = path.strip_suffix("/value").unwrap_or(path);
        let node = pointer(doc, path)?;
        let value = || node.get("value")?.as_str();
        let count = match kind(node) {
            NodeKind::Code => line_feeds(&join_blank_lines(value()?)),
            NodeKind::LiteralInline | NodeKind::Math => line_feeds(value()?),
            _ => return None,
        };
        (count > 0).then(|| (path.to_string(), count))
    };
    named.iter().filter_map(lines).collect()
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

/// Whether `node` has no content, so that no source holds it.
fn is_empty(node: V<'_>) -> bool {
    let is_blank = |child: V<'_>| match kind(child) {
        NodeKind::SoftBreak => true,
        NodeKind::Text => (child.get("value")).is_none_or(|value| value.as_str() == Some("")),
        _ => false,
    };
    matches!(kind(node), NodeKind::Paragraph | NodeKind::Heading)
        && children(node).iter().all(is_blank)
}

fn is_same_leaf(node: V<'_>, part: V<'_>) -> bool {
    ty(node) == ty(part)
        && child_blocks(node).is_empty()
        && node_key(node, false) == node_key(part, false)
}

/// The pairs of a node and of the part it reads back as, by index. Where a node gives no part or more than one, equal
/// blocks at both ends are paired, and between them the nodes whose order leaves one choice.
fn places(nodes: &[V<'_>], parts: &[V<'_>]) -> Vec<(usize, usize)> {
    let pairs = nodes.iter().zip(parts);
    if nodes.len() == parts.len() {
        return (pairs.enumerate())
            .filter(|(_, (node, part))| ty(**node) == ty(**part))
            .map(|(at, _)| (at, at))
            .collect();
    }
    let same = |(node, part): &(&V<'_>, &V<'_>)| is_same_leaf(**node, **part);
    let start = pairs.take_while(same).count();
    let left = nodes.get(start..).unwrap_or_default();
    let read = parts.get(start..).unwrap_or_default();
    let behind = left.iter().rev().zip(read.iter().rev());
    let end = behind.take_while(same).count();
    let left = left.get(..left.len() - end).unwrap_or_default();
    let read = read.get(..read.len() - end).unwrap_or_default();
    let between: Vec<_> = if left.len() < read.len() {
        // Of a node that reads back as two, the first one has its first block.
        only_places(left, read, |node| !child_blocks(node).is_empty())
    } else {
        let places = only_places(read, left, |_| false);
        places
            .into_iter()
            .map(|(part, node)| (node, part))
            .collect()
    };
    let between = (between.into_iter()).map(|(node, part)| (start + node, start + part));
    (0..start)
        .map(|at| (at, at))
        .chain(between)
        .chain((1..=end).map(|at| (nodes.len() - at, parts.len() - at)))
        .collect()
}

/// The place in `many` of each of `few` whose type and order leave one choice, and the first place of each that
/// `takes_first`.
fn only_places(
    nodes: &[V<'_>],
    many: &[V<'_>],
    takes_first: impl Fn(V<'_>) -> bool,
) -> Vec<(usize, usize)> {
    let few: Vec<_> = nodes.iter().map(|node| ty(*node)).collect();
    let many: Vec<_> = many.iter().map(|node| ty(*node)).collect();
    let first = first_places(few.iter(), many.iter());
    let last = first_places(few.iter().rev(), many.iter().rev());
    let (Some(first), Some(last)) = (first, last) else {
        return Vec::new();
    };
    let last = last.into_iter().rev().map(|at| many.len() - 1 - at);
    (first.into_iter().zip(last).zip(nodes).enumerate())
        .filter(|(_, ((first, last), node))| first == last || takes_first(**node))
        .map(|(at, ((place, _), _))| (at, place))
        .collect()
}

/// The places in `many` where the types `few` stand in order, each the first that fits.
fn first_places<T: PartialEq>(
    mut few: impl Iterator<Item = T>,
    many: impl Iterator<Item = T>,
) -> Option<Vec<usize>> {
    let mut many = many.enumerate();
    few.try_fold(Vec::new(), |mut places, ty| {
        places.push(many.find(|(_, part)| *part == ty)?.0);
        Some(places)
    })
}

struct Walk<'a, 'r, 't> {
    /// The blocks of the read-back by type and first line. No two blocks of one type that hold no block start on one
    /// line.
    blocks: HashMap<(&'r str, i64), V<'r>>,
    lines: HashMap<String, usize>,
    lost: &'a HashSet<String>,
    /// The lines that the spans before the current block add.
    added: i64,
    found: BlockReadback<'t>,
}

impl<'r> Walk<'_, 'r, '_> {
    fn collect(&mut self, node: V<'r>) {
        let children = child_blocks(node);
        if let (true, Some(line)) = (children.is_empty(), pos_field(node, "startLine")) {
            self.blocks.insert((ty(node), line), node);
        }
        for child in children {
            self.collect(child);
        }
    }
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
        let read = read.map(child_blocks).unwrap_or_default();
        let written = blocks.iter().filter(|child| !is_empty(**child)).count();
        let is_each = written == read.len();
        let standing = steps.iter().zip(&blocks).enumerate();
        let (places_of, nodes): (Vec<_>, Vec<_>) = standing
            .filter(|(_, (step, child))| {
                !is_empty(**child) && (is_each || !self.lost.contains(*step))
            })
            .map(|(at, (_, child))| (at, *child))
            .unzip();
        let part_at: HashMap<_, _> = places(&nodes, &read)
            .into_iter()
            .filter_map(|(node, part)| Some((*places_of.get(node)?, *read.get(part)?)))
            .collect();
        let before = self.added;
        let mut gone = Vec::new();
        for (at, (step, child)) in steps.iter().zip(&blocks).enumerate() {
            if self.visit(*child, part_at.get(&at).copied(), step) {
                gone.push((step.clone(), *child));
            }
        }
        // The caption of a block stands behind its children.
        self.added = before + signed(self.lines.get(path).copied().unwrap_or(0));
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

    fn visit_block(&mut self, node: V<'t>, read: Option<V<'_>>, path: &str) -> bool {
        let before = self.added;
        let own = self.lines.get(path).copied();
        self.added += signed(own.unwrap_or(0));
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
