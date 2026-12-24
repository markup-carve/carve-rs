//! The nodes of a snippet definition by their path in a copy of it. A copy in a
//! fallback has the extensions in their core form (C2-X-022), so a path there is
//! read through the form each one took.

use super::{PathItem, Pending, Place, TOP, secondary_node_paths};
use crate::ast;
use crate::snippet::expand::core_form::{Shape, Wrap, block_shape, inline_shape};
use std::collections::HashMap;

/// The authored path and the node of each path in a copy, both below the definition.
pub(super) type Index<'n, 'a> = HashMap<String, (String, &'n ast::Node<'a>)>;

struct Item<'n, 'a> {
    node: &'n ast::Node<'a>,
    copy: String,
    authored: String,
    /// The core form of an extension whose element this item is.
    shape: Option<Shape>,
}

/// Indexed once for all copied findings of a definition.
pub(super) fn index<'n, 'a>(root: &'n ast::Node<'a>, core: bool) -> Index<'n, 'a> {
    let mut todo = vec![Item {
        node: root,
        copy: String::new(),
        authored: String::new(),
        shape: None,
    }];
    let mut found = HashMap::new();
    while let Some(item) = todo.pop() {
        for (field, held) in fields(item.node) {
            let (copy, authored) = match &item.shape {
                None => (
                    format!("{}{field}", item.copy),
                    format!("{}{field}", item.authored),
                ),
                Some(shape) if shape.field == field => (
                    format!("{}/children", item.copy),
                    format!("{}{field}", item.authored),
                ),
                Some(_) => continue,
            };
            match held {
                PathItem::One(node, _) => todo.push(Item {
                    node,
                    copy,
                    authored,
                    shape: None,
                }),
                PathItem::Array(nodes, _) => items(nodes, core, &copy, authored, &mut todo),
            }
        }
        found.insert(item.copy, (item.authored, item.node));
    }
    found
}

/// The node lists and single nodes of `node`, each with its field path.
fn fields<'n, 'a>(node: &'n ast::Node<'a>) -> Vec<(String, PathItem<'n, 'a>)> {
    let top = Place {
        anchor: 0,
        core: false,
        step: TOP,
        used: None,
    };
    let mut pending = Pending::default();
    if let Some(children) = node.children() {
        pending.list(children, &top, "/children");
    }
    secondary_node_paths(node, &top, &mut pending);
    let Pending { items, steps } = pending;
    let named = items.into_iter().map(|item| {
        let (PathItem::Array(_, place) | PathItem::One(_, place)) = &item;
        (steps.path(place.step), item)
    });
    named.collect()
}

/// Adds the items the list `nodes` has in the copy: a bare extension gives those of its own list.
fn items<'n, 'a>(
    nodes: &'n [ast::Node<'a>],
    core: bool,
    copy: &str,
    authored: String,
    todo: &mut Vec<Item<'n, 'a>>,
) {
    let mut at = 0;
    let mut lists = vec![(nodes.iter().enumerate(), authored)];
    while let Some((list, prefix)) = lists.last_mut() {
        let Some((i, node)) = list.next() else {
            lists.pop();
            continue;
        };
        let authored = format!("{prefix}/{i}");
        let shape = if core { shape_of(node) } else { None };
        if shape.as_ref().is_some_and(|shape| shape.wrap == Wrap::Bare) {
            lists.push((
                fallback(node).iter().enumerate(),
                format!("{authored}/fallback"),
            ));
            continue;
        }
        todo.push(Item {
            node,
            copy: format!("{copy}/{at}"),
            authored,
            shape,
        });
        at += 1;
    }
}

fn shape_of(node: &ast::Node<'_>) -> Option<Shape> {
    match node {
        ast::Node::InlineExtension(ext) => Some(inline_shape(&ext.owned())),
        ast::Node::BlockExtension(ext) => Some(block_shape(&ext.owned())),
        _ => None,
    }
}

fn fallback<'n, 'a>(node: &'n ast::Node<'a>) -> &'n [ast::Node<'a>] {
    match node {
        ast::Node::InlineExtension(ext) => ext.fallback.as_deref().unwrap_or_default(),
        ast::Node::BlockExtension(ext) => ext.fallback,
        _ => &[],
    }
}
