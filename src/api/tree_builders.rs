//! The tree builders of C2-T-082. Each returns the owned node that
//! [`super::decode_tree`] gives for its JSON value; [`Tree::try_from_document`]
//! checks the document they end up in.
//!
//! [`Tree::try_from_document`]: super::Tree::try_from_document

use crate::ast::ListSpacing;
use crate::ast::owned::{
    CellParagraph, Children, Code, CodeBlock, Emphasis, Heading, Link, List, ListItem, Marker,
    Node, Paragraph, Strong, Table, TableBody, TableCell, TableHead, TableRow, Text,
};

/// One child given to a builder: a node, or a string that stands for a text
/// node in inline children and for a paragraph in list item children.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Child {
    /// A node, kept as given.
    Node(Node),
    /// A string.
    Text(String),
}

impl From<Node> for Child {
    fn from(node: Node) -> Self {
        Self::Node(node)
    }
}

impl From<&str> for Child {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Child {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// The children a builder takes: one string, one node, or a list of nodes and strings.
pub trait IntoChildren {
    /// The children in order.
    fn into_children(self) -> Vec<Child>;
}

impl IntoChildren for &str {
    fn into_children(self) -> Vec<Child> {
        vec![self.into()]
    }
}

impl IntoChildren for String {
    fn into_children(self) -> Vec<Child> {
        vec![self.into()]
    }
}

impl IntoChildren for Node {
    fn into_children(self) -> Vec<Child> {
        vec![self.into()]
    }
}

impl<T: Into<Child>> IntoChildren for Vec<T> {
    fn into_children(self) -> Vec<Child> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<T: Into<Child>, const N: usize> IntoChildren for [T; N] {
    fn into_children(self) -> Vec<Child> {
        self.into_iter().map(Into::into).collect()
    }
}

/// The options of [`bullet_list`].
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct BulletListOptions {
    /// `tight` by default.
    pub spacing: ListSpacing,
}

impl BulletListOptions {
    /// These options with `spacing`.
    #[must_use]
    pub fn spacing(mut self, spacing: ListSpacing) -> Self {
        self.spacing = spacing;
        self
    }
}

/// The options of [`ordered_list`].
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct OrderedListOptions {
    /// The first number; 1 by default, and a start of 1 is left out of the tree.
    pub start: Option<u64>,
    /// `tight` by default.
    pub spacing: ListSpacing,
}

impl OrderedListOptions {
    /// These options with `start`.
    #[must_use]
    pub fn start(mut self, start: u64) -> Self {
        self.start = Some(start);
        self
    }

    /// These options with `spacing`.
    #[must_use]
    pub fn spacing(mut self, spacing: ListSpacing) -> Self {
        self.spacing = spacing;
        self
    }
}

/// The options of [`table`].
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TableOptions {
    /// Whether the first row is the header row.
    pub header: bool,
}

impl TableOptions {
    /// These options with `header`.
    #[must_use]
    pub fn header(mut self, header: bool) -> Self {
        self.header = header;
        self
    }
}

fn inlines(children: impl IntoChildren) -> Children {
    children
        .into_children()
        .into_iter()
        .map(|child| match child {
            Child::Node(node) => node,
            Child::Text(value) => text(value),
        })
        .collect::<Vec<_>>()
        .into()
}

/// A `text` node.
#[must_use]
pub fn text(value: impl Into<String>) -> Node {
    Node::Text(Box::new(Text {
        value: value.into().into(),
        ..Text::default()
    }))
}

/// An `emphasis` node.
#[must_use]
pub fn emphasis(children: impl IntoChildren) -> Node {
    Node::Emphasis(Box::new(Emphasis {
        children: inlines(children),
        ..Emphasis::default()
    }))
}

/// A `strong` node.
#[must_use]
pub fn strong(children: impl IntoChildren) -> Node {
    Node::Strong(Box::new(Strong {
        children: inlines(children),
        ..Strong::default()
    }))
}

/// A `code` node.
#[must_use]
pub fn code(value: impl Into<String>) -> Node {
    Node::Code(Box::new(Code {
        value: value.into().into(),
        ..Code::default()
    }))
}

/// A `link` node with `href`.
#[must_use]
pub fn link(href: impl Into<String>, children: impl IntoChildren) -> Node {
    Node::Link(Box::new(Link {
        href: Some(href.into().into()),
        children: inlines(children),
        ..Link::default()
    }))
}

/// A `paragraph` node.
#[must_use]
pub fn paragraph(children: impl IntoChildren) -> Node {
    Node::Paragraph(Box::new(Paragraph {
        children: inlines(children),
        ..Paragraph::default()
    }))
}

/// A `heading` node of `level`, 1 to 6.
#[must_use]
pub fn heading(level: u8, children: impl IntoChildren) -> Node {
    Node::Heading(Box::new(Heading {
        level: i64::from(level),
        children: inlines(children),
        ..Heading::default()
    }))
}

/// A `list_item` node; a string child is a paragraph holding it.
#[must_use]
pub fn list_item(children: impl IntoChildren) -> Node {
    let blocks: Vec<Node> = children
        .into_children()
        .into_iter()
        .map(|child| match child {
            Child::Node(node) => node,
            Child::Text(value) => paragraph(value),
        })
        .collect();
    Node::ListItem(Box::new(ListItem {
        children: blocks.into(),
        ..ListItem::default()
    }))
}

fn list(items: impl IntoIterator<Item = Node>, marker: Marker, spacing: ListSpacing) -> Node {
    Node::List(Box::new(List {
        marker,
        spacing,
        children: items.into_iter().collect::<Vec<_>>().into(),
        ..List::default()
    }))
}

/// A `list` with the bullet `-`.
#[must_use]
pub fn bullet_list(items: impl IntoIterator<Item = Node>, options: BulletListOptions) -> Node {
    let marker = Marker {
        kind: "bullet".to_owned(),
        bullet: Some("-".to_owned()),
        ..Marker::default()
    };
    list(items, marker, options.spacing)
}

/// A `list` numbered `1.` and up.
#[must_use]
pub fn ordered_list(items: impl IntoIterator<Item = Node>, options: OrderedListOptions) -> Node {
    let marker = Marker {
        kind: "ordered".to_owned(),
        style: Some("1".to_owned()),
        delimiter: Some(".".to_owned()),
        start: options
            .start
            .filter(|&start| start != 1)
            .map(|start| i64::try_from(start).unwrap_or(i64::MAX)),
        ..Marker::default()
    };
    list(items, marker, options.spacing)
}

fn table_cell(cell: Vec<Child>, header: bool) -> Node {
    let content = CellParagraph {
        children: inlines(cell),
        ..CellParagraph::default()
    };
    Node::TableCell(Box::new(TableCell {
        header,
        children: vec![Node::CellParagraph(Box::new(content))].into(),
        ..TableCell::default()
    }))
}

fn table_row(cells: Vec<Vec<Child>>, header: bool) -> Node {
    let cells: Vec<Node> = cells
        .into_iter()
        .map(|cell| table_cell(cell, header))
        .collect();
    Node::TableRow(Box::new(TableRow {
        children: cells.into(),
        ..TableRow::default()
    }))
}

/// A `table` with one column per cell of its longest row; with `header` the
/// first row is the head row.
#[must_use]
pub fn table<R, C>(rows: impl IntoIterator<Item = R>, options: TableOptions) -> Node
where
    R: IntoIterator<Item = C>,
    C: IntoChildren,
{
    let mut rows: std::collections::VecDeque<Vec<Vec<Child>>> = rows
        .into_iter()
        .map(|cells| cells.into_iter().map(IntoChildren::into_children).collect())
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let columns: Vec<Node> = (0..width)
        .map(|_| Node::TableColumn(Box::default()))
        .collect();
    let mut groups = Vec::with_capacity(2);
    let head = if options.header {
        rows.pop_front()
    } else {
        None
    };
    if let Some(first) = head {
        groups.push(Node::TableHead(Box::new(TableHead {
            children: vec![table_row(first, true)].into(),
            ..TableHead::default()
        })));
    }
    if !rows.is_empty() {
        let body: Vec<Node> = rows
            .into_iter()
            .map(|cells| table_row(cells, false))
            .collect();
        groups.push(Node::TableBody(Box::new(TableBody {
            children: body.into(),
            ..TableBody::default()
        })));
    }
    Node::Table(Box::new(Table {
        columns: columns.into(),
        children: groups.into(),
        ..Table::default()
    }))
}

/// A `code_block`; a line feed is appended to text that has none, and
/// `language` is its `syntax`.
#[must_use]
pub fn code_block(value: impl Into<String>, language: Option<&str>) -> Node {
    let mut value = value.into();
    if !value.is_empty() && !value.ends_with('\n') {
        value.push('\n');
    }
    Node::CodeBlock(Box::new(CodeBlock {
        value: value.into(),
        syntax: language.map(Into::into),
        ..CodeBlock::default()
    }))
}
