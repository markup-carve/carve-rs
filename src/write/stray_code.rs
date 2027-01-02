//! C2-W-088: a loss ends the escape rounds of a block, and the backticks of its texts keep the escapes of the last
//! round. Two of them can form a span. Such a block is written again with a backslash at every backtick of its texts.

use super::for_each_owned_node_mut;
use super::grammar::content_label;
use super::live_text::{unescaped, without_live_text};
use super::node::{for_each_slot, id, is_inline_parent, kind, pointer, s, text, ty};
use super::{Settings, write_value};
use crate::api::{Entry, LayoutRecord};
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::hash::AddrSet;
use crate::view::V;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

/// The source of a write and its losses.
pub(crate) type Written = (String, Vec<Entry>);

const STRUCTURE: &str = "structure-unspellable";

#[derive(Clone)]
struct Span {
    /// The type and the value.
    key: String,
    range: Option<(usize, usize)>,
}

/// The inline content of a block, or its title.
#[derive(Default)]
struct Leaf {
    /// The path and the value of each text that can take an escape. The label of a collapsed or shortcut reference is
    /// its key.
    texts: Vec<(String, String)>,
    /// The code, math, literal and raw spans.
    spans: Vec<Span>,
    /// The spelling of each text that the write reports. It keeps the escapes of the reported openers.
    lost: Vec<String>,
    /// The spelling of the other texts, where one is reported.
    kept: String,
}

impl Leaf {
    fn add(&mut self, node: V<'_>, path: &str, keyed: bool) {
        match kind(node) {
            NodeKind::Text if !keyed => self.texts.push((path.to_string(), text(node).to_string())),
            NodeKind::Code | NodeKind::Math | NodeKind::LiteralInline | NodeKind::RawInline => {
                self.spans.push(Span {
                    key: format!("{} {}", ty(node), s(node, "value").unwrap_or_default()),
                    range: node.offsets(),
                });
            }
            _ => {}
        }
        let keyed = keyed || content_label(node);
        for_each_slot(node, false, &mut |nodes, step, single| {
            for (at, child) in nodes.iter().enumerate() {
                self.add(
                    child,
                    &child_path(path, step, (!single).then_some(at)),
                    keyed,
                );
            }
        });
    }

    /// How many spans of the leaf `read` of `source` neither this leaf nor a report of its texts holds.
    fn strays(&self, read: &Self, source: &str) -> usize {
        let mut left: HashMap<&str, usize> = HashMap::new();
        for span in &self.spans {
            *left.entry(&span.key).or_default() += 1;
        }
        let mut count = 0;
        for span in &read.spans {
            match left.get_mut(span.key.as_str()) {
                Some(held) if *held > 0 => *held -= 1,
                _ if self.reports(span, source) => {}
                _ => count += 1,
            }
        }
        count
    }

    /// Whether `span` stands in a reported text, and in no other.
    fn reports(&self, span: &Span, source: &str) -> bool {
        if self.lost.is_empty() {
            return false;
        }
        let Some(written) = span
            .range
            .and_then(|(start, end)| source.get(start..end))
            .map(unescaped)
        else {
            return false;
        };
        !self.kept.contains(&written) && self.lost.iter().any(|text| text.contains(&written))
    }
}

fn child_path(path: &str, step: &str, at: Option<usize>) -> String {
    match at {
        Some(at) => format!("{path}/{step}/{at}"),
        None => format!("{path}/{step}"),
    }
}

/// The leaves of a tree in document order.
#[derive(Default)]
struct Leaves {
    list: Vec<Leaf>,
    /// The place in the list by the path of the nodes.
    places: HashMap<String, usize>,
}

impl Leaves {
    fn of(doc: V<'_>) -> Self {
        let mut leaves = Self::default();
        leaves.add(doc, "");
        leaves
    }

    fn add(&mut self, node: V<'_>, path: &str) {
        for_each_slot(node, false, &mut |nodes, step, single| {
            if step.starts_with("metadata") {
                return;
            }
            let is_leaf = step == "title" || (step == "children" && is_inline_parent(node));
            let mut leaf = Leaf::default();
            for (at, child) in nodes.iter().enumerate() {
                let child_path = child_path(path, step, (!single).then_some(at));
                if is_leaf {
                    leaf.add(child, &child_path, false);
                } else {
                    self.add(child, &child_path);
                }
            }
            if is_leaf {
                self.places
                    .insert(format!("{path}/{step}"), self.list.len());
                self.list.push(leaf);
            }
        });
    }

    /// The places of the leaf that holds the node or field at `path`, or of the leaves below it.
    fn places_at(&self, path: &str) -> Vec<usize> {
        if let Some(place) = self.place(path) {
            return vec![place];
        }
        let is_below = |held: &str| {
            held.strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
        };
        let below = self.places.iter().filter(|(held, _)| is_below(held));
        below.map(|(_, place)| *place).collect()
    }

    /// The place of the leaf that holds the node or field at `path`.
    fn place(&self, path: &str) -> Option<usize> {
        path.match_indices('/')
            .find_map(|(end, _)| self.places.get(path.get(..end)?))
            .copied()
    }

    /// Adds each text that `entries` report to its leaf. A text that lost a line feed keeps its escapes.
    fn add_lost_texts(&mut self, doc: V<'_>, entries: &[Entry]) {
        let mut reported: HashSet<&str> = HashSet::new();
        for entry in entries {
            let Some(path) = entry.path.as_deref().and_then(|p| p.strip_suffix("/value")) else {
                continue;
            };
            let Some(node) = pointer(doc, path).filter(|node| kind(*node) == NodeKind::Text) else {
                continue;
            };
            if let Some(leaf) = self.place(path).and_then(|at| self.list.get_mut(at))
                && !text(node).contains('\n')
            {
                leaf.lost.push(unescaped(text(node)));
                reported.insert(path);
            }
        }
        for leaf in self.list.iter_mut().filter(|leaf| !leaf.lost.is_empty()) {
            for (path, value) in &leaf.texts {
                if !reported.contains(path.as_str()) {
                    leaf.kept.push_str(&unescaped(value));
                }
            }
        }
    }

    /// All leaves as one.
    fn joined(&self) -> Leaf {
        let mut all = Leaf::default();
        for leaf in &self.list {
            all.spans.extend_from_slice(&leaf.spans);
            all.lost.extend_from_slice(&leaf.lost);
            all.kept.push_str(&leaf.kept);
            all.kept.push('\n');
        }
        all
    }

    /// The spans that `written` reads as and the tree does not hold. `found` are more reports of the same write.
    fn strays(&self, (source, entries): &Written, found: &[Entry]) -> Option<Strays> {
        let arena = crate::Arena::for_input(source);
        let options = crate::RenderOptions::default();
        let (read, _, _) = crate::prepare(source, &options, &arena, &mut Vec::new()).ok()?;
        let read = Self::of(V::Doc(arena.alloc(read)));
        if read.list.len() != self.list.len() {
            // A loss can split a leaf or join two; then the leaves with a loss stand for those with a stray span.
            let entries = entries.iter().chain(found);
            let paths = entries.filter_map(|entry| entry.path.as_deref());
            return Some(Strays {
                count: self.joined().strays(&read.joined(), source),
                leaves: paths.flat_map(|path| self.places_at(path)).collect(),
                by_leaf: None,
            });
        }
        let counts = self.list.iter().zip(&read.list);
        let counts: Vec<_> = counts
            .map(|(held, read)| held.strays(read, source))
            .collect();
        let strayed = counts.iter().enumerate().filter(|(_, count)| **count > 0);
        Some(Strays {
            count: counts.iter().sum(),
            leaves: strayed.map(|(at, _)| at).collect(),
            by_leaf: Some(counts),
        })
    }
}

struct Strays {
    count: usize,
    /// The places of the leaves with one.
    leaves: HashSet<usize>,
    /// The count of each leaf, where the leaves read are those of the tree.
    by_leaf: Option<Vec<usize>>,
}

impl Strays {
    /// The leaves with fewer stray spans in `second`, unless all of them have fewer.
    fn improved(&self, second: &Self) -> Option<HashSet<usize>> {
        let (first, second) = (self.by_leaf.as_ref()?, second.by_leaf.as_ref()?);
        let is_fewer = |at: &usize| second.get(*at) < first.get(*at);
        let improved: HashSet<_> = self.leaves.iter().copied().filter(is_fewer).collect();
        (improved.len() < self.leaves.len()).then_some(improved)
    }
}

/// The first private-use character from `code` on that none of `sources` holds.
pub(super) fn unused_character(code: u32, sources: &[&str]) -> Option<char> {
    let mut private = (code..=0xF8FF).filter_map(char::from_u32);
    private.find(|c| !sources.iter().any(|source| source.contains(*c)))
}

thread_local! {
    /// The characters that stand for an escape in the write that runs, whose parse therefore proves nothing.
    static STAND_INS: Cell<Option<[char; 2]>> = const { Cell::new(None) };
}

/// Whether `source` holds a character that stands for an escape in this write.
pub(super) fn holds_stand_in(source: &str) -> bool {
    STAND_INS.get().is_some_and(|signs| source.contains(signs))
}

/// The texts of some leaves with two characters that are no markup for every backtick, as wide as its escape. The escapes
/// of the other characters are then those of the text without a span.
pub(crate) struct EscapedCode {
    /// The value of each text by its path.
    values: HashMap<String, String>,
    tick: char,
    /// The backslash of an escape. A backslash before a backtick takes two.
    slash: char,
}

/// More about the first write for [`without_hinted_strays`].
#[derive(Default)]
pub(super) struct Hints<'a> {
    /// Further reports. They name leaves to escape and excuse no span.
    pub(super) found: &'a [Entry],
    /// The paths of the tables that keep their texts.
    pub(super) held: Vec<String>,
}

impl Hints<'_> {
    fn holds(&self, path: &str) -> bool {
        self.held.iter().any(|table| {
            path.strip_prefix(table.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

impl EscapedCode {
    fn of(
        leaves: &Leaves,
        strayed: &HashSet<usize>,
        source: &str,
        hints: &Hints<'_>,
    ) -> Option<Self> {
        let chosen = strayed.iter().filter_map(|at| leaves.list.get(*at));
        let texts = chosen.flat_map(|leaf| &leaf.texts);
        let texts: Vec<_> = texts.filter(|(path, _)| !hints.holds(path)).collect();
        if !texts.iter().any(|(_, value)| value.contains('`')) {
            return None;
        }
        let mut sources: Vec<&str> = texts.iter().map(|(_, value)| value.as_str()).collect();
        sources.push(source);
        let tick = unused_character(0xE100, &sources)?;
        let slash = unused_character(u32::from(tick) + 1, &sources)?;
        let mut values = HashMap::new();
        let mut behind: Option<(&str, bool)> = None;
        for (path, value) in texts.iter().rev() {
            let before_tick =
                behind.is_some_and(|(next, is_ticked)| is_ticked && adjoin(path, next));
            let (value, is_ticked) = marked(value, before_tick, tick, slash);
            behind = Some((path, is_ticked));
            values.insert(path.clone(), value);
        }
        Some(Self {
            values,
            tick,
            slash,
        })
    }

    pub(crate) fn put_in_document(&self, doc: &mut Document) {
        for_each_owned_node_mut(doc, &mut |node, path| {
            if let Node::Text(text) = node
                && let Some(value) = self.values.get(path)
            {
                text.value = value.as_str().into();
            }
            false
        });
    }

    /// The write of the JSON tree `doc` with these texts.
    pub(crate) fn write_json(&self, mut doc: serde_json::Value, settings: &Settings) -> Written {
        for (path, value) in &self.values {
            if let Some(text) = doc.pointer_mut(&format!("{path}/value")) {
                *text = value.as_str().into();
            }
        }
        let (source, entries) = write_value(&doc, settings);
        (without_live_text(V::Json(&doc), source, &entries), entries)
    }

    /// Moves the wrap places (C2-L-020) of a layout record to the changed texts.
    pub(crate) fn put_in_layout(&self, layout: &mut LayoutRecord) {
        for wrap in layout
            .nodes
            .iter_mut()
            .filter_map(|node| node.wraps.as_mut())
            .flatten()
        {
            let value = self.values.get(&wrap.path);
            if let Some(moved) = value.and_then(|value| self.offset_in(value, wrap.offset)) {
                wrap.offset = moved;
            }
        }
    }

    /// The place in the changed text `value` of the byte `offset` of the text.
    fn offset_in(&self, value: &str, offset: usize) -> Option<usize> {
        let mut held = 0;
        let mut chars = value.chars();
        while held < offset {
            let c = chars.next()?;
            if c == self.slash {
                chars.next();
                held += 1;
            } else {
                held += c.len_utf8();
            }
        }
        (held == offset).then(|| value.len() - chars.as_str().len())
    }

    fn spelled(&self, source: &str) -> String {
        source.replace(self.slash, "\\").replace(self.tick, "`")
    }
}

/// Whether the text at `next` follows the one at `path` in the same list.
fn adjoin(path: &str, next: &str) -> bool {
    let (Some((list, at)), Some((next_list, next))) =
        (path.rsplit_once('/'), next.rsplit_once('/'))
    else {
        return false;
    };
    list == next_list
        && at
            .parse::<usize>()
            .is_ok_and(|at| next.parse() == Ok(at + 1))
}

/// `value` with an escape for each backtick, and whether a backslash in front of it needs one too. `before_tick` tells
/// that of the text behind `value`.
fn marked(value: &str, mut before_tick: bool, tick: char, slash: char) -> (String, bool) {
    let mut reversed = Vec::with_capacity(value.len());
    for c in value.chars().rev() {
        match c {
            '`' => reversed.extend([tick, slash]),
            '\\' if before_tick => reversed.extend([slash, slash]),
            _ => reversed.push(c),
        }
        before_tick = c == '`' || (c == '\\' && before_tick);
    }
    (reversed.into_iter().rev().collect(), before_tick)
}

/// How many stray spans `written`, a write of `doc`, reads as and how many texts it reports, with the texts and spans of
/// the table cells that it reports.
pub(super) fn lost_texts(doc: V<'_>, written: &Written) -> usize {
    let mut leaves = Leaves::of(doc);
    leaves.add_lost_texts(doc, &written.1);
    let mut reported = AddrSet::default();
    for entry in &written.1 {
        let path = entry.path.as_deref().unwrap_or("");
        let named = pointer(doc, path.strip_suffix("/value").unwrap_or(path));
        let Some(node) = named.filter(|node| {
            matches!(kind(*node), NodeKind::Text)
                || entry.code == STRUCTURE && kind(*node) == NodeKind::TableCell
        }) else {
            continue;
        };
        add_leaves(node, &mut reported);
    }
    reported.len() + leaves.strays(written, &[]).map_or(0, |strays| strays.count)
}

/// Adds the nodes at and below `node` that have none below them.
fn add_leaves(node: V<'_>, leaves: &mut AddrSet<usize>) {
    let mut is_leaf = true;
    for_each_slot(node, false, &mut |nodes, _, _| {
        for node in nodes {
            is_leaf = false;
            add_leaves(node, leaves);
        }
    });
    if is_leaf {
        leaves.insert(id(node));
    }
}

/// The paths of the reports of nodes and of fields other than a value, which an escape must not add to.
pub(super) fn other_loss_paths(entries: &[Entry]) -> impl Iterator<Item = &str> {
    entries.iter().filter_map(|entry| {
        let path = entry.path.as_deref().unwrap_or("");
        (entry.code == STRUCTURE || !path.ends_with("/value")).then_some(path)
    })
}

/// `first`, a write of `doc`. Where it reads as a span that `doc` does not hold, `again` writes the leaves with one with
/// every backtick of their texts escaped. That write stands if it gives fewer such spans and loses no more nodes.
pub(crate) fn without_stray_code(
    doc: V<'_>,
    first: Written,
    again: impl Fn(&EscapedCode) -> Option<Written>,
) -> Written {
    without_hinted_strays(doc, first, &Hints::default(), again)
}

/// [`without_stray_code`] with `hints` about `first`.
pub(super) fn without_hinted_strays(
    doc: V<'_>,
    first: Written,
    hints: &Hints<'_>,
    again: impl Fn(&EscapedCode) -> Option<Written>,
) -> Written {
    if (first.1.is_empty() && hints.found.is_empty()) || !first.0.contains('`') {
        return first;
    }
    let mut leaves = Leaves::of(doc);
    leaves.add_lost_texts(doc, &first.1);
    let Some(strays) = leaves.strays(&first, hints.found) else {
        return first;
    };
    let write = |chosen: &HashSet<usize>| {
        let escaped = EscapedCode::of(&leaves, chosen, &first.0, hints)?;
        let (source, entries) = {
            let _writing = crate::scoped::set(&STAND_INS, Some([escaped.tick, escaped.slash]));
            again(&escaped)?
        };
        let second = (escaped.spelled(&source), entries);
        let left = leaves.strays(&second, &[])?;
        let keeps_nodes = other_loss_paths(&second.1).count() <= other_loss_paths(&first.1).count();
        let stands = if hints.found.is_empty() {
            left.count < strays.count && keeps_nodes
        } else {
            // The reports of the repair, which gives such hints, tell what both lose. A span that joins cells can leave
            // none to count.
            left.count <= strays.count
        };
        stands.then_some((second, left))
    };
    let Some((second, left)) = write(&strays.leaves) else {
        return first;
    };
    // A leaf that keeps its stray spans keeps its spelling too.
    let improved = strays.improved(&left).and_then(|improved| write(&improved));
    improved.map_or(second, |(third, _)| third)
}
