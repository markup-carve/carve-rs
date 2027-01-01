//! Facts the writer reads once from a JSON tree, and the attribute-line rewrite
//! of written source.

use super::Value;
use super::blank_scan::is_blank_body;
use super::{
    flatten, is_plain_imp_text, is_plain_text, loss_entry, markers, node, pairs, unhosted_fields,
};
use crate::api::Entry;
use crate::ast::NodeKind;
use crate::shared_value::Value as Imp;
use crate::view::{Arr, V};
use crate::write::grammar::ch;

/// The whole-tree checks the writer makes on a supplied JSON tree, read in one walk: each tree
/// walk of a large import misses the cache throughout.
#[allow(clippy::struct_excessive_bools)] // one flag per check
#[derive(Clone, Copy)]
pub(crate) struct JsonFacts {
    /// [`has_attribute_lines`]
    pub(super) attribute_lines: bool,
    /// [`has_adjacent_plain_text`]
    pub(super) adjacent_plain_text: bool,
    /// A text value holds a space or tab that can end a line, as in `trim::has_spaced_text`.
    pub(super) spaced_text: bool,
    /// [`pairs::json_has_mark_text`]
    pub(super) mark_text: bool,
    /// A table cell spans more than one row or column, as in `spans::json_has_counts`.
    pub(super) counts: bool,
    /// A link's first child is a text starting with a caret: a superset of [`check::holds_caret_link`].
    pub(super) caret_link: bool,
    /// A table cell has a `span` field.
    pub(super) span_marks: bool,
    /// A caption or a table cell holds blocks that source cannot hold ([`flatten::is_block_slot`]).
    pub(super) block_slots: bool,
    /// A node [`markers::report`] reads: a caption, a definition term or description.
    pub(super) marker_nodes: bool,
    /// [`json_estimate`]
    pub(super) estimate: usize,
    /// [`unhosted_fields::holds`]
    pub(crate) unhosted_fields: bool,
    /// An item, a description or a term holds nothing that is written.
    pub(super) empty_bodies: bool,
    /// Such a body holds a CR alone at the end of a line.
    cr_bodies: bool,
    /// An extension has a source, whose fallback may leave such a body.
    extension_sources: bool,
    /// The tree holds a line block.
    line_blocks: bool,
    /// The tree holds a line comment.
    comments: bool,
    /// The number of table cells.
    cells: usize,
    /// The count of each [`COUNTED`] node type, for the GFM import assessments (carve#7059).
    nodes: [u32; COUNTED.len()],
}

/// The node types whose count the GFM import assessments compare.
pub(super) const COUNTED: [NodeKind; 22] = [
    NodeKind::Admonition,
    NodeKind::Autolink,
    NodeKind::BlockQuote,
    NodeKind::Code,
    NodeKind::CodeBlock,
    NodeKind::Delete,
    NodeKind::Div,
    NodeKind::Emphasis,
    NodeKind::Footnote,
    NodeKind::FootnoteRef,
    NodeKind::Frontmatter,
    NodeKind::HardBreak,
    NodeKind::Heading,
    NodeKind::Image,
    NodeKind::Link,
    NodeKind::List,
    NodeKind::Math,
    NodeKind::RawBlock,
    NodeKind::RawInline,
    NodeKind::Strong,
    NodeKind::Table,
    NodeKind::ThematicBreak,
];

/// The index of `kind` in [`COUNTED`].
pub(super) fn counted_at(kind: NodeKind) -> Option<usize> {
    COUNTED.iter().position(|&counted| counted == kind)
}

impl JsonFacts {
    /// The open values wait in a `Vec`: the tree of a chain of includes nests past the depth of one file.
    pub(super) fn of(doc: &Value) -> Self {
        let mut facts = Self::of_parts();
        let mut pending = vec![doc];
        while let Some(value) = pending.pop() {
            let size = match value {
                Value::String(s) => s.len().saturating_mul(2).saturating_add(2),
                _ => 2,
            };
            facts.estimate = facts.estimate.saturating_add(size);
            match value {
                Value::Array(items) => {
                    if !facts.adjacent_plain_text {
                        facts.adjacent_plain_text =
                            items.windows(2).any(|pair| pair.iter().all(is_plain_text));
                    }
                    pending.extend(items.iter().rev());
                }
                Value::Object(map) => {
                    facts.read(V::Json(value));
                    pending.extend(map.values().rev());
                }
                _ => {}
            }
        }
        facts
    }

    /// [`JsonFacts::of`] in one pass without recursion, `None` where a path of `doc` holds more than `limit`
    /// nodes of the kinds `nests` counts as nesting blocks or inlines.
    pub(crate) fn checked(
        doc: &Imp,
        limit: usize,
        nests: impl Fn(&str) -> (bool, bool),
    ) -> Option<Self> {
        let mut facts = Self::of_parts();
        let mut pending = vec![(doc, 0usize, 0usize)];
        while let Some((value, blocks, inlines)) = pending.pop() {
            facts.estimate = facts.estimate.saturating_add(match value {
                Imp::String(s) => s.len().saturating_mul(2).saturating_add(2),
                _ => 2,
            });
            match value {
                Imp::Array(items) => {
                    if !facts.adjacent_plain_text {
                        facts.adjacent_plain_text = items
                            .windows(2)
                            .any(|pair| pair.iter().all(is_plain_imp_text));
                    }
                    pending.extend(items.iter().rev().map(|v| (v, blocks, inlines)));
                }
                Imp::Object(map) => {
                    let (block, inline) = nests(facts.read(V::Imp(value)));
                    let blocks = blocks + usize::from(block);
                    let inlines = inlines + usize::from(inline);
                    if blocks > limit || inlines > limit {
                        return None;
                    }
                    pending.extend(map.values().rev().map(|v| (v, blocks, inlines)));
                }
                _ => {}
            }
        }
        Some(facts)
    }

    pub(super) const fn of_parts() -> Self {
        Self {
            attribute_lines: false,
            adjacent_plain_text: false,
            spaced_text: false,
            mark_text: false,
            counts: false,
            caret_link: false,
            span_marks: false,
            block_slots: false,
            marker_nodes: false,
            unhosted_fields: false,
            empty_bodies: false,
            cr_bodies: false,
            extension_sources: false,
            line_blocks: false,
            comments: false,
            estimate: 0,
            cells: 0,
            nodes: [0; COUNTED.len()],
        }
    }

    /// The facts of the importer's own tree `doc` as the writer reads them.
    pub(crate) fn of_imported(doc: &Imp) -> Self {
        Self::checked(doc, usize::MAX, |_| (false, false)).unwrap_or_else(Self::of_parts)
    }

    /// The facts of the copy of the tree with the marks of [`spans::add`]: empty cells, each with a `span`.
    pub(super) const fn with_marks(mut self) -> Self {
        self.span_marks = true;
        self.cells = usize::MAX;
        self
    }

    /// The number of `kind` nodes in the tree, where `kind` is one of [`COUNTED`].
    pub(crate) fn nodes(&self, kind: &str) -> Option<usize> {
        let at = counted_at(NodeKind::from_name(kind))?;
        self.nodes.get(at).map(|&n| n as usize)
    }

    /// Whether a line block may hold a line comment, as in `LineBlockComments`.
    pub(crate) const fn line_comments(&self) -> bool {
        self.line_blocks && self.comments
    }

    /// The facts of a tree from which those comments are gone.
    pub(crate) const fn without_line_comments(mut self) -> Self {
        self.comments = false;
        self
    }

    /// Whether a row can hold more generated empty cells than C2-L-035 allows: no more rows than breaks, and no more
    /// columns than cells.
    pub(crate) fn may_pass_row_limit(&self) -> bool {
        let breaks = counted_at(NodeKind::HardBreak).and_then(|at| self.nodes.get(at));
        // The marks of a counted span are more cells.
        let cells = if self.counts { usize::MAX } else { self.cells };
        breaks.is_some_and(|&n| cells.saturating_mul(n as usize) > flatten::EMPTY_CELLS)
    }

    /// Whether [`super::empty_bodies`] may change the tree. `crs`: whether a line of one CR is blank.
    pub(crate) const fn may_fill(&self, crs: bool) -> bool {
        self.has_empty_bodies(crs) || self.extension_sources
    }

    /// Whether a body is left with no content or has a blank start.
    pub(crate) const fn has_empty_bodies(&self, crs: bool) -> bool {
        self.empty_bodies || (crs && self.cr_bodies)
    }

    /// The facts of a tree whose empty bodies are filled.
    pub(crate) const fn filled(mut self) -> Self {
        self.empty_bodies = false;
        self.cr_bodies = false;
        self.extension_sources = false;
        self
    }

    pub(crate) fn has_code(&self) -> bool {
        counted_at(NodeKind::Code)
            .and_then(|at| self.nodes.get(at))
            .is_some_and(|&n| n != 0)
    }

    fn read_body(&mut self, node: V<'_>) {
        if !self.empty_bodies && is_blank_body(node, true) {
            self.empty_bodies = is_blank_body(node, false);
            self.cr_bodies |= !self.empty_bodies;
        }
    }

    fn read_text(&mut self, text: &str) {
        self.spaced_text = self.spaced_text || super::trim::spaced(text);
        self.mark_text = self.mark_text || pairs::marked_text(text);
    }

    /// The checks on one object, its type returned. Only the keys its type needs are looked up: each key
    /// compared is a read of its own allocation.
    pub(super) fn read<'v>(&mut self, node: V<'v>) -> &'v str {
        let field = |key: &str| node.get(key);
        let kind = node.ty().as_str().unwrap_or("");
        self.attribute_lines = self.attribute_lines || holds_value_line_feed(field("attrs"));
        let nk = match node {
            V::Node(n) => n.kind(),
            _ => NodeKind::from_name(kind),
        };
        if let Some(n) = counted_at(nk).and_then(|at| self.nodes.get_mut(at)) {
            *n = n.saturating_add(1);
        }
        self.block_slots = self.block_slots || flatten::is_block_slot(node, nk);
        self.marker_nodes |= markers::is_marker(nk);
        self.unhosted_fields = self.unhosted_fields || unhosted_fields::holds(node, nk);
        match nk {
            NodeKind::Text => {
                self.read_text(field("value").and_then(V::as_str).unwrap_or(""));
            }
            NodeKind::LineBlock => self.line_blocks = true,
            NodeKind::Comment => self.comments = true,
            NodeKind::Footnote
            | NodeKind::ListItem
            | NodeKind::DefinitionDescription
            | NodeKind::DefinitionTerm
            | NodeKind::Heading => {
                self.read_body(node);
            }
            NodeKind::BlockExtension | NodeKind::InlineExtension => {
                self.extension_sources |= field("source").is_some();
            }
            NodeKind::TableCell => {
                self.cells += 1;
                let counted = |v: Option<V<'_>>| v.and_then(V::as_i64).unwrap_or(1) > 1;
                self.counts |= counted(field("colspan")) || counted(field("rowspan"));
                self.span_marks |= field("span").is_some();
            }
            NodeKind::Link => {
                self.caret_link |= opens_with_caret(field("children"));
            }
            _ => {}
        }
        kind
    }
}

fn holds_value_line_feed(attrs: Option<V<'_>>) -> bool {
    let pairs = attrs.and_then(|a| a.get("keyValues")).and_then(V::as_array);
    let holds = |pair: V<'_>| pair.item(1).as_str().is_some_and(|v| v.contains('\n'));
    pairs.is_some_and(|pairs| pairs.iter().any(holds))
}

fn opens_with_caret(children: Option<V<'_>>) -> bool {
    children
        .and_then(V::as_array)
        .and_then(Arr::first)
        .and_then(|t| t.get("value"))
        .and_then(V::as_str)
        .is_some_and(|t| t.starts_with(ch::CARET))
}

/// C2-W-050: a key value cannot carry a line feed in its one-line brace block.
#[cfg(test)]
pub(super) fn has_attribute_lines(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            holds_value_line_feed(map.get("attrs").map(V::Json))
                || map.values().any(has_attribute_lines)
        }
        Value::Array(items) => items.iter().any(has_attribute_lines),
        _ => false,
    }
}

pub(super) fn replace_attribute_lines(value: &mut Value, path: &str, losses: &mut Vec<Entry>) {
    match value {
        Value::Object(map) => {
            if let Some(pairs) = map
                .get_mut("attrs")
                .and_then(|a| a.get_mut("keyValues"))
                .and_then(Value::as_array_mut)
            {
                for (index, pair) in pairs.iter_mut().enumerate() {
                    if let Some(Value::String(text)) = pair.get_mut(1)
                        && text.contains('\n')
                    {
                        *text = text.replace('\n', " ");
                        losses.push(loss_entry(
                            "field-unspellable",
                            "Carve source cannot spell a line feed in an attribute value".into(),
                            format!("{path}/attrs/keyValues/{index}/1"),
                            None,
                        ));
                    }
                }
            }
            // C2-W-158: the fields of a node, then its slots in C2-L-011 order, so the losses stand in document order.
            let slots: Vec<&str> = map
                .get("type")
                .and_then(Value::as_str)
                .map(|t| {
                    let mut names = vec!["title", "children", "caption"];
                    for p in node::slot_paths(NodeKind::from_name(t)) {
                        if let Some(first) = p.first()
                            && !names.contains(&first.as_str())
                        {
                            names.push(first.as_str());
                        }
                    }
                    names
                })
                .unwrap_or_default();
            let mut order: Vec<(usize, &str, &mut Value)> = map
                .iter_mut()
                .filter(|(key, _)| key.as_str() != "attrs")
                .map(|(key, child)| {
                    let at = slots.iter().position(|s| s == key).map_or(0, |i| i + 1);
                    (at, key.as_str(), child)
                })
                .collect();
            order.sort_by_key(|(at, _, _)| *at);
            for (_, key, child) in order {
                replace_attribute_lines(
                    child,
                    &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                    losses,
                );
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                replace_attribute_lines(item, &format!("{path}/{index}"), losses);
            }
        }
        _ => {}
    }
}
