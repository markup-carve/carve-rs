//! C2-W-088: the containers in which a block, a table cell, a line or a term is written and read alone, so that its
//! lines read as they do in place.

use super::is_block_parent;
use crate::ast::{
    self, BlockQuote, DefinitionDescription, DefinitionList, LineBlock, Node, NodeKind, Table,
    TableBody, TableRow,
};
use crate::view::{Arr, Frame, V};
use crate::write::Pool;
use crate::write::node::{N, children, id, kind, task, task_mark};

/// A block to read alone, and its place in its container.
#[derive(Clone, Copy)]
pub(super) struct Block<'t> {
    pub node: N<'t>,
    pub parent: Option<&'t Self>,
    pub at: usize,
}

pub(super) fn frame<'t>(pool: &'t Pool, node: V<'t>, children: &[V<'t>]) -> V<'t> {
    V::Frame(pool.alloc(Frame {
        node,
        children: pool.slice(children.iter().copied()),
    }))
}

fn holder<'t>(pool: &'t Pool, node: Node<'t>, children: &[V<'t>]) -> V<'t> {
    frame(pool, V::Node(pool.alloc(node)), children)
}

pub(super) fn filler(pool: &Pool) -> V<'_> {
    let text = Node::Text(pool.alloc(ast::Text {
        value: "x",
        ..Default::default()
    }));
    V::Node(pool.alloc(Node::Paragraph(pool.alloc(ast::Paragraph {
        children: pool.one(text),
        ..Default::default()
    }))))
}

/// `node` in containers that read its lines as its own do: a table, line block or description list in its own place,
/// then a list item, or a quote.
pub(super) fn in_container<'t>(pool: &'t Pool, node: N<'t>, block: Block<'t>) -> N<'t> {
    let Some(parent) = block.parent else {
        return node;
    };
    let table_row = |node| {
        let row = holder(
            pool,
            Node::TableRow(pool.alloc(TableRow::default())),
            &[node],
        );
        holder(
            pool,
            Node::TableBody(pool.alloc(TableBody::default())),
            &[row],
        )
    };
    let inner = match kind(parent.node) {
        NodeKind::Table => {
            let table = Node::Table(pool.alloc(Table::default()));
            holder(pool, table, &[table_row(node)])
        }
        NodeKind::LineBlock => {
            let lines = Node::LineBlock(pool.alloc(LineBlock::default()));
            holder(pool, lines, &[node])
        }
        NodeKind::DefinitionList => {
            let description =
                Node::DefinitionDescription(pool.alloc(DefinitionDescription::default()));
            let description = holder(pool, description, &[filler(pool)]);
            let list = Node::DefinitionList(pool.alloc(DefinitionList::default()));
            holder(pool, list, &[node, description])
        }
        _ => return in_blocks(pool, node, parent, block.at),
    };
    in_container(pool, inner, *parent)
}

/// `node` as a block of `parent`. In an item, a description or a note, a bullet, a bare dot or a marker of value 1
/// opens a list below a paragraph (C2-B-015); only the first block of an item can start with a task box (C2-B-046).
fn in_blocks<'t>(pool: &'t Pool, node: N<'t>, parent: &Block<'t>, at: usize) -> N<'t> {
    let outer = kind(parent.node);
    let is_item = outer == NodeKind::ListItem;
    if !is_item && !matches!(outer, NodeKind::DefinitionDescription | NodeKind::Footnote) {
        let quote = Node::BlockQuote(pool.alloc(BlockQuote::default()));
        return holder(pool, quote, &[node]);
    }
    let first = is_item && at == 0;
    let task = task(parent.node).filter(|_| first).and_then(task_mark);
    let item = Node::ListItem(pool.alloc(ast::ListItem {
        task: task.map(|mark| ast::Task { mark }),
        ..Default::default()
    }));
    let item = if first {
        holder(pool, item, &[node])
    } else {
        holder(pool, item, &[filler(pool), node])
    };
    let list = Node::List(pool.alloc(ast::List {
        marker: ast::Marker {
            kind: "bullet",
            bullet: Some("-"),
            ..Default::default()
        },
        spacing: ast::ListSpacing::Tight,
        ..Default::default()
    }));
    holder(pool, list, &[item])
}

/// `node` without its blocks, which are read alone themselves: a plain paragraph stands for them, since they can end
/// the container early.
pub(super) fn without_blocks<'t>(pool: &'t Pool, node: N<'t>, is_alone: bool) -> N<'t> {
    if is_alone && kind(node) == NodeKind::Table {
        frame(pool, node, &[])
    } else if is_block_parent(node) && !children(node).is_empty() {
        frame(pool, node, &[filler(pool)])
    } else {
        node
    }
}

/// What `read`, the parse of `tree`, holds for `node` inside it, or for its first part where it splits.
pub(super) fn read_in<'a>(node: N<'_>, tree: N<'_>, read: Arr<'a>) -> Option<V<'a>> {
    let (mut outer, mut found) = (tree, read);
    if id(tree) == id(node) {
        return found.first();
    }
    // Every container holds one block, or a filler and one block.
    let mut count = 1;
    loop {
        let held = found.last()?;
        if kind(held) != kind(outer) || found.len() != count {
            return None;
        }
        let inside = children(outer);
        found = children(held);
        if let Some(at) = inside.iter().position(|child| id(child) == id(node)) {
            return found.get(at);
        }
        count = inside.len();
        outer = inside.last()?;
    }
}
