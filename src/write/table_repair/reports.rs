//! What the entries of a write report, by the node that each names, and the entries of the losses that the repair adds.

use super::cell_forms::NodeLoss;
use super::kept::Kept;
use crate::api::ByteRange;
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Frame, V};
use crate::write::flatten::flatten;
use crate::write::independent_losses::ancestors;
use crate::write::node::{declares_identity, id, kind, pointer, span, trees_equal, ty};
use crate::write::unhosted_fields::holds_foreign_data;
use crate::write::{Entry, Pool, facts, loss_entry};
use serde_json::json;

pub(super) const STRUCTURE: &str = "structure-unspellable";
pub(super) const FIELD: &str = "field-unspellable";

/// `node`, whose field `children` is empty, with `children`.
pub(super) fn frame<'t>(pool: &'t Pool, node: V<'t>, children: &[V<'t>]) -> V<'t> {
    V::Frame(pool.alloc(Frame {
        node,
        children: pool.slice(children.iter().copied()),
    }))
}

/// The field that holds the content of a leaf.
pub(super) const CONTENT_FIELDS: [&str; 3] = ["value", "href", "src"];

/// The fields of a cell beside its content and its spans.
pub(super) const CELL_FIELDS: [&str; 10] = [
    "header",
    "align",
    "valign",
    "attrs",
    "lang",
    "dir",
    "scope",
    "headerIds",
    "metadata",
    "data",
];

/// The supplied tree, and the copy of it that is written where a slot holds blocks (`flatten.rs`).
pub(super) struct Trees<'t> {
    pub(super) supplied: V<'t>,
    pub(super) written: V<'t>,
    /// The copies of each supplied node, without those of a node that the copy itself loses or changes.
    copies: AddrMap<usize, Vec<usize>>,
    /// The supplied node of each copy.
    origins: AddrMap<usize, V<'t>>,
}

impl<'t> Trees<'t> {
    pub(super) fn of(pool: &'t Pool, supplied: V<'t>, layout: Option<&[facts::Entry]>) -> Self {
        let mut trees = Self {
            supplied,
            written: supplied,
            copies: AddrMap::default(),
            origins: AddrMap::default(),
        };
        let Some((flat, written)) = flatten(supplied, pool, layout) else {
            return trees;
        };
        trees.written = written;
        let reported = flat.reported();
        for (copy, node) in flat.pairs(written, supplied) {
            if kind(copy) == kind(node) && !reported.contains(&id(node)) {
                trees.copies.entry(id(node)).or_default().push(id(copy));
            }
            trees.origins.insert(id(copy), node);
        }
        trees
    }

    fn is_same(&self) -> bool {
        id(self.supplied) == id(self.written)
    }

    /// The nodes of the written tree that stand for `node` of the supplied one.
    pub(super) fn written_as(&self, node: V<'_>) -> Vec<usize> {
        if self.is_same() {
            return vec![id(node)];
        }
        self.copies.get(&id(node)).cloned().unwrap_or_default()
    }

    /// The supplied node that `node` of the written tree stands for.
    pub(super) fn supplied_node(&self, node: V<'t>) -> V<'t> {
        self.origins.get(&id(node)).copied().unwrap_or(node)
    }

    /// `loss` at the supplied node; `None` for a text that the copy made, whose block it reports.
    pub(super) fn supplied_loss(&self, loss: &NodeLoss<'t>) -> Option<NodeLoss<'t>> {
        if self.is_same() {
            return Some(*loss);
        }
        let node = *self.origins.get(&id(loss.node))?;
        Some(NodeLoss { node, ..*loss })
    }
}

/// The counts of a span place the cells of other rows, also where the source holds less of them.
const SPAN_FIELDS: [&str; 2] = ["colspan", "rowspan"];

/// The nodes that the entries of a write name.
#[derive(Default)]
pub(super) struct Named<'t> {
    /// Those named themselves or by a field.
    pub(super) any: AddrSet<usize>,
    /// Those lost as a whole.
    pub(super) whole: AddrSet<usize>,
    /// Those whose content is lost at its field.
    content: AddrSet<usize>,
    /// The lost fields by their node.
    pub(super) fields: AddrMap<usize, Vec<String>>,
    /// The steps from each supplied node to its lost fields and to the lost values inside one. Unlike `fields`, it has those
    /// of a node that its copy loses.
    steps: AddrMap<usize, Vec<String>>,
    /// The nodes with a lost field as a source of their own reads (`kept.rs`).
    pub(super) kept: Kept<'t>,
    identity_v1: bool,
}

impl Named<'_> {
    pub(super) fn of(trees: &Trees<'_>, entries: &[Entry]) -> Self {
        let mut named = Self {
            identity_v1: declares_identity(trees.supplied),
            ..Self::default()
        };
        for entry in entries {
            let path = entry.path.as_deref().unwrap_or("");
            let Some((node, step)) = node_at(trees.supplied, path) else {
                continue;
            };
            if let Some(step) = step.strip_prefix('/') {
                named.steps.entry(id(node)).or_default().push(step.into());
            }
            let nodes = trees.written_as(node);
            if entry.code == STRUCTURE && step.is_empty() {
                named.whole.extend(&nodes);
            } else if CONTENT_FIELDS.contains(&step.trim_start_matches('/')) {
                named.content.extend(&nodes);
            }
            if let Some(field) = step.strip_prefix('/')
                && !SPAN_FIELDS.contains(&field)
            {
                for node in &nodes {
                    named.fields.entry(*node).or_default().push(field.into());
                }
            }
            named.any.extend(nodes);
        }
        named
    }

    /// `node` with the children `children`, without its positions. Of a field that a report names it has what a source
    /// holds, since the rest would be a loss of its own again.
    pub(super) fn copy_with<'t>(&self, pool: &'t Pool, node: V<'_>, children: &[V<'t>]) -> V<'t> {
        let is_lost = |name: &str| self.loses(node, name);
        let mut copy = json!({"children": []});
        if let Some(fields) = copy.as_object_mut() {
            node.each(&mut |name, value| {
                if !matches!(name, "children" | "pos") && !is_lost(name) {
                    fields.insert(name.into(), value.to_value());
                }
            });
            if is_lost("attrs")
                && let Some(attrs) = self.kept.field(node, "attrs")
            {
                fields.insert("attrs".into(), attrs.to_value());
            }
        }
        frame(pool, V::Json(pool.json(copy)), children)
    }

    /// Whether a report names the field `name` of `node` or a value inside it.
    pub(super) fn loses(&self, node: V<'_>, name: &str) -> bool {
        let mut lost = self.fields.get(&id(node)).into_iter().flatten();
        lost.any(|field| field.split('/').next() == Some(name))
    }

    /// The steps from the supplied `node` to its lost fields and to the lost values inside one.
    pub(super) fn steps_of(&self, node: V<'_>) -> &[String] {
        self.steps.get(&id(node)).map_or(&[], Vec::as_slice)
    }

    /// The fields of `cell` beside its content and its spans that `back` has otherwise.
    pub(super) fn lost_fields(&self, cell: V<'_>, back: V<'_>) -> Vec<&'static str> {
        let is_lost = |field: &&str| match (cell.get(field), back.get(field)) {
            (None, None) => false,
            _ if *field == "data" && !holds_foreign_data(cell, self.identity_v1) => false,
            _ => !trees_equal(cell.at(field), back.at(field)),
        };
        CELL_FIELDS.into_iter().filter(is_lost).collect()
    }

    /// Notes the added `loss`.
    pub(super) fn add(&mut self, loss: &NodeLoss<'_>) {
        let node = id(loss.node);
        self.any.insert(node);
        match loss.field {
            None => self.whole.insert(node),
            Some(field) => CONTENT_FIELDS.contains(&field) && self.content.insert(node),
        };
    }

    /// Whether a report names the node `node`, the field of its content, or its name, which is the text of a tag.
    pub(super) fn loses_content(&self, node: usize) -> bool {
        let mut fields = self.fields.get(&node).into_iter().flatten();
        self.content.contains(&node)
            || self.whole.contains(&node)
            || fields.any(|field| field == "name")
    }

    /// Whether a report names `node`, the field of its content, or a node that it stands in. `above` leads to those.
    pub(super) fn holds(&self, node: V<'_>, above: &AddrMap<usize, usize>) -> bool {
        let mut parents = std::iter::successors(above.get(&id(node)), |at| above.get(at));
        let node = id(node);
        self.content.contains(&node)
            || self.whole.contains(&node)
            || parents.any(|at| self.whole.contains(at))
    }
}

/// The node that `path` names or whose field it names, with the rest of the path.
pub(super) fn node_at<'t, 'p>(doc: V<'t>, path: &'p str) -> Option<(V<'t>, &'p str)> {
    std::iter::once(path).chain(ancestors(path)).find_map(|at| {
        let node = pointer(doc, at)?;
        (kind(node) != NodeKind::Unknown).then(|| (node, path.get(at.len()..).unwrap_or("")))
    })
}

pub(super) fn entry_of(loss: &NodeLoss<'_>, path: &str) -> Entry {
    let node = loss.node;
    let range = span(node).map(|(start_offset, end_offset)| ByteRange {
        start_offset,
        end_offset,
    });
    match loss.field {
        None => {
            let message = format!("Carve source cannot spell a {} node here", ty(node));
            loss_entry(STRUCTURE, message, path.to_string(), range)
        }
        Some(field) => {
            let message = format!(
                "Carve source cannot spell field {field} of a {} node here",
                ty(node)
            );
            loss_entry(FIELD, message, format!("{path}/{field}"), range)
        }
    }
}
