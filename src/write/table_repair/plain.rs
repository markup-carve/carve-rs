//! Whether a document needs the repair. Tables that do not: beside their lost soft breaks they hold only content that no source needs an escape for.

use super::cell_forms::{is_blank, list_of, value_of};
use super::reports::STRUCTURE;
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::{for_each_slot, has, id, is_inline_parent, kind, pointer, s};

use crate::write::{Entry, Settings, children, has_loss};
use std::collections::HashSet;

/// Whether a loss of `entries`, the reports of a write of `doc`, can hide one in a table.
pub(crate) fn needs_repair(doc: V<'_>, settings: &Settings, entries: &[Entry]) -> bool {
    has_loss(entries)
        && !entries.iter().any(|entry| entry.code == "writer-refused")
        && loses_beside_table(doc, entries)
        && (settings.scope.is_some() || !need_no_repair(doc, entries))
}

/// Whether a block of `doc` holds both a table and a loss.
fn loses_beside_table(doc: V<'_>, entries: &[Entry]) -> bool {
    let block_of = |entry: &Entry| {
        let mut steps = entry.path.as_deref()?.split('/').skip(1);
        (steps.next()? == "children").then_some(())?;
        steps.next()?.parse::<usize>().ok()
    };
    let lossy: HashSet<_> = entries.iter().filter_map(block_of).collect();
    let mut pending: Vec<_> = lossy
        .iter()
        .filter_map(|at| children(doc).get(*at))
        .collect();
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Table {
            return true;
        }
        if !is_inline_parent(node) || has(node, "caption") {
            for_each_slot(node, false, &mut |nodes, _, _| pending.extend(nodes.iter()));
        }
    }
    false
}

/// Whether each of `entries`, the losses of `doc`, is a soft break in a table that needs no repair.
fn need_no_repair(doc: V<'_>, entries: &[Entry]) -> bool {
    let blocks = children(doc);
    // Another block may define a term that a plain text spells.
    let is_known = |block| {
        matches!(
            kind(block),
            NodeKind::Table | NodeKind::Paragraph | NodeKind::Heading | NodeKind::ThematicBreak
        )
    };
    let mut seen = AddrSet::default();
    blocks.iter().all(is_known)
        && entries.iter().all(|entry| {
            let path = entry.path.as_deref().unwrap_or("");
            let block = path
                .strip_prefix("/children/")
                .and_then(|rest| rest.split('/').next()?.parse::<usize>().ok())
                .and_then(|at| blocks.get(at));
            entry.code == STRUCTURE
                && block.is_some_and(|block| !seen.insert(id(block)) || is_plain_table(block))
                && pointer(doc, path).is_some_and(|node| kind(node) == NodeKind::SoftBreak)
        })
}

fn has_only(node: V<'_>, names: &[&str]) -> bool {
    let mut only = true;
    node.each(&mut |name, value| {
        only &= matches!(name, "type" | "pos") || names.contains(&name) || value.is_null();
    });
    only
}

fn is_plain_table(table: V<'_>) -> bool {
    let is_plain_group = |group: V<'_>| {
        let rows = list_of(group, "children");
        kind(group) != NodeKind::Comment
            && has_only(group, &["children"])
            && !rows.is_empty()
            && rows.iter().all(is_plain_row)
    };
    kind(table) == NodeKind::Table
        && has_only(table, &["columns", "children"])
        && list_of(table, "children").iter().all(is_plain_group)
}

fn is_plain_row(row: V<'_>) -> bool {
    let is_plain_cell = |cell: V<'_>| {
        has_only(cell, &["children", "header", "align"])
            && list_of(cell, "children").iter().all(|block| {
                kind(block) == NodeKind::CellParagraph
                    && has_only(block, &["children"])
                    && is_plain_run(list_of(block, "children"))
            })
    };
    has_only(row, &["children"]) && list_of(row, "children").iter().all(is_plain_cell)
}

fn is_wrapper(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::Strong | NodeKind::Emphasis | NodeKind::Link
    )
}

/// Whether blanks stand between each text and wrapper of `nodes`, and nowhere else at the ends of a text.
fn is_plain_run(nodes: Arr<'_>) -> bool {
    let nodes: Vec<_> = nodes.iter().collect();
    nodes.iter().enumerate().all(|(at, node)| {
        let last = at.checked_sub(1).and_then(|last| nodes.get(last)).copied();
        let next = nodes.get(at + 1).copied();
        match kind(*node) {
            NodeKind::SoftBreak => next.is_none_or(|next| kind(next) != NodeKind::SoftBreak),
            NodeKind::Text => is_plain_text(*node, last, next),
            _ => is_wrapper(*node) && is_plain_wrapper(*node, next),
        }
    })
}

fn is_plain_text(node: V<'_>, last: Option<V<'_>>, next: Option<V<'_>>) -> bool {
    let value = value_of(node);
    has_only(node, &["value"])
        && !value.trim_matches(' ').is_empty()
        && next.is_none_or(|next| kind(next) != NodeKind::Text)
        && value.starts_with(is_blank) == last.is_some_and(is_wrapper)
        && value.ends_with(is_blank) == next.is_some_and(is_wrapper)
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | ','))
}

fn is_plain_wrapper(node: V<'_>, next: Option<V<'_>>) -> bool {
    let nodes = list_of(node, "children");
    let is_href = |href: &str| !href.is_empty() && href.chars().all(|c| c.is_ascii_alphanumeric());
    has_only(node, &["children", "href"])
        && (kind(node) != NodeKind::Link || s(node, "href").is_some_and(is_href))
        && next.is_none_or(|next| !is_wrapper(next))
        && nodes
            .single()
            .is_some_and(|text| kind(text) == NodeKind::Text && is_plain_text(text, None, None))
}
