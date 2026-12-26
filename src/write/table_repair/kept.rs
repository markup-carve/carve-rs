//! What a source holds of the fields that a report names and of a copied extension, as the node reads in a cell of its own.

use super::cell_forms::{Item, is_qualified};
use super::form_tables::cell_table;
use super::reports::{CONTENT_FIELDS, Trees, node_at};
use super::written::written_nodes;
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use crate::write::inline::is_inline_node;
use crate::write::node::{id, is_inline_parent, kind, s};
use crate::write::{Entry, Pool, children};
use serde_json::json;
use std::fmt::Write as _;

/// A node to read alone: its written copies, and what stands for it in the cell.
pub(super) struct Sample<'t> {
    ids: Vec<usize>,
    node: V<'t>,
    pub(super) table: V<'t>,
}

#[derive(Default, Clone)]
pub(super) struct Kept<'t> {
    /// What each node of the written tree reads as.
    nodes: AddrMap<usize, V<'t>>,
}

impl<'t> Kept<'t> {
    pub(super) fn holds(&self, node: V<'_>) -> bool {
        self.nodes.contains_key(&id(node))
    }

    pub(super) fn field(&self, node: V<'_>, name: &str) -> Option<V<'t>> {
        self.nodes.get(&id(node))?.get(name)
    }

    /// Whether `read` is the copied extension `node`. Another place can add an abbreviation to its content.
    pub(super) fn is_copy(&self, node: V<'_>, read: V<'_>) -> bool {
        let own = self.nodes.get(&id(node)).copied();
        own.is_some_and(|own| {
            s(own, "name") == s(read, "name") && content_of(own) == content_of(read)
        })
    }

    /// What the first cell of each table of `read`, the source of `samples`, holds.
    pub(super) fn of(samples: &[Sample<'_>], read: V<'t>) -> Self {
        let mut kept = Self::default();
        if children(read).len() < samples.len() {
            return kept;
        }
        for (sample, table) in samples.iter().zip(children(read)) {
            let cell = table.lookup("/children/0/children/0/children/0/children/0");
            let back = cell.and_then(|cell| children(cell).last());
            if let Some(back) = back.filter(|back| kind(*back) == kind(sample.node)) {
                kept.nodes.extend(sample.ids.iter().map(|at| (*at, back)));
            }
        }
        kept
    }
}

/// The content of `node` as text with the types of the nodes in it, without abbreviations.
fn content_of(node: V<'_>) -> String {
    let mut out = String::new();
    let mut pending: Vec<_> = children(node).iter().rev().collect();
    while let Some(node) = pending.pop() {
        if !matches!(kind(node), NodeKind::Text | NodeKind::Abbreviation) {
            let _ = write!(out, "\0{:?}\0", kind(node));
        }
        out.push_str(s(node, "value").unwrap_or(""));
        pending.extend(children(node).iter().rev());
    }
    out
}

/// The nodes of a table with a lost field beside their content, and the copied extensions but those in `lost`.
pub(super) fn samples<'t>(
    pool: &'t Pool,
    trees: &Trees<'t>,
    entries: &[Entry],
    lost: &AddrSet<usize>,
) -> Vec<Sample<'t>> {
    let mut seen = AddrSet::default();
    let named = entries.iter().filter_map(|entry| {
        let (node, step) = node_at(trees.supplied, entry.path.as_deref()?)?;
        // The last span of a code run gives the run its attributes.
        let is_end = step.is_empty() && kind(node) == NodeKind::Code && node.get("attrs").is_some();
        let field = step.strip_prefix('/').or(is_end.then_some("attrs"))?;
        let is_part = matches!(
            kind(node),
            NodeKind::TableHead
                | NodeKind::TableBody
                | NodeKind::TableFoot
                | NodeKind::TableRow
                | NodeKind::TableCell
        );
        let is_kept = is_part && field.starts_with("attrs")
            || is_inline_node(kind(node)) && !CONTENT_FIELDS.contains(&field);
        (is_kept && seen.insert(id(node))).then(|| (node, trees.written_as(node)))
    });
    let mut nodes: Vec<_> = named.collect();
    let sampled: AddrSet<_> = nodes
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    if trees.written.get("extensions").is_some() {
        let copied = written_nodes(trees.written, lost)
            .into_iter()
            .filter(|node| {
                kind(*node) == NodeKind::InlineExtension
                    && is_qualified(*node)
                    && !lost.contains(&id(*node))
                    && !sampled.contains(&id(*node))
            });
        nodes.extend(copied.map(|node| (node, vec![id(node)])));
    }
    let sample = |(node, ids)| sample_of(pool, node, ids);
    nodes.into_iter().map(sample).collect()
}

/// The node itself with a word as its content, or a strong with the attributes of a part of a table.
fn sample_of<'t>(pool: &'t Pool, node: V<'t>, ids: Vec<usize>) -> Sample<'t> {
    let is_inline = is_inline_node(kind(node));
    let mut copy = if is_inline {
        node.to_value()
    } else {
        json!({"type": "strong", "attrs": node.at("attrs").to_value()})
    };
    if (!is_inline || is_inline_parent(node) && !is_qualified(node))
        && let Some(fields) = copy.as_object_mut()
    {
        fields.insert("children".into(), json!([{"type": "text", "value": "x"}]));
    }
    let node = V::Json(pool.json(copy));
    let word = V::Json(pool.json(json!({"type": "text", "value": "x "})));
    let items = [word, node].map(|node| Item {
        node,
        from: Vec::new(),
    });
    let table = cell_table(pool, &items);
    Sample { ids, node, table }
}
