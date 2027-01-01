//! A recognized `carve.listTable` extension as the table the Markdown writer
//! already handles (carve#2392, carve-js#5829).

use super::common::{Exporter, children, list, slot, sv, ty};
use super::places::NodeId;
use crate::view::JsonTree;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

const MAX_COUNT: usize = 10_000;

fn value<'v>(attrs: Option<&'v Value>, key: &str) -> Option<&'v str> {
    attrs?
        .get("keyValues")?
        .as_array()?
        .iter()
        .find(|kv| {
            kv.get(0)
                .and_then(Value::as_str)
                .is_some_and(|name| name.eq_ignore_ascii_case(key))
        })?
        .get(1)?
        .as_str()
}

fn count(attrs: Option<&Value>, key: &str) -> usize {
    match value(attrs, key) {
        Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
            v.parse::<usize>().map_or(MAX_COUNT, |n| n.min(MAX_COUNT))
        }
        _ => 0,
    }
}

fn alignment(written: &str) -> Option<&'static str> {
    match written.trim().to_lowercase().as_str() {
        "left" => Some("left"),
        "right" => Some("right"),
        "center" => Some("center"),
        _ => None,
    }
}

/// A node of `kind` with `fields`; built by moving, as `json!` would copy embedded values.
fn node(kind: &str, fields: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    map.insert("type".into(), kind.into());
    for (key, value) in fields {
        map.insert(key.into(), value);
    }
    Value::Object(map)
}

fn text(value: &str) -> Value {
    node("text", vec![("value", value.into())])
}

/// The cell a span mark joins: the one above or the one on its left.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Row,
    Column,
}

impl Mark {
    fn name(self) -> &'static str {
        match self {
            Self::Row => "rowspan",
            Self::Column => "colspan",
        }
    }
}

/// A cell is a span mark only as the bare `^` or `<`; an escaped `\^` spans
/// two source bytes and stays text.
fn span(item: &Value, blocks: &[&Value]) -> Option<Mark> {
    if item.get("attrs").is_some() {
        return None;
    }
    let [paragraph] = blocks else { return None };
    if ty(paragraph) != "paragraph" {
        return None;
    }
    let [only] = children(paragraph) else {
        return None;
    };
    if ty(only) != "text" || !one_byte(only) {
        return None;
    }
    match sv(only, "value") {
        Some("^") => Some(Mark::Row),
        Some("<") => Some(Mark::Column),
        _ => None,
    }
}

/// True for a node without a position (an AST JSON tree) or one spanning one source byte.
fn one_byte(node: &Value) -> bool {
    let Some(pos) = node.get("pos") else {
        return true;
    };
    let at = |key: &str| pos.get(key).and_then(Value::as_u64);
    match (at("startOffset"), at("endOffset")) {
        (Some(start), Some(end)) => end.checked_sub(start) == Some(1),
        _ => true,
    }
}

/// What a cell of the made table writes.
pub(super) enum Content<'v> {
    /// A `^` or `<` that joins another cell.
    Span,
    /// The inline nodes of the only block with text.
    Inlines(&'v [Value]),
    Blocks(Vec<&'v Value>),
    /// The children of a paragraph in the made cell, each a copy of the node here or made for the cell.
    Joined(Vec<Option<&'v Value>>),
}

/// The blocks of a cell whose caption stands behind them in the line, in source order.
type Hosts<'v> = Vec<&'v Value>;

/// The list item a cell of the made table is read from, and what it writes. The content stays in the list table
/// where it can, so that its nodes keep their identity and are not copied.
pub(super) struct Source<'v> {
    pub item: &'v Value,
    pub content: Content<'v>,
    pub captioned: Hosts<'v>,
}

fn cell(entry: Entry<'_>, header: bool, mark: Option<Mark>) -> (Value, Source<'_>) {
    let Entry { item, blocks } = entry;
    if let Some(mark) = mark {
        let fields = vec![("header", false.into()), ("span", mark.name().into())];
        let source = Source {
            item,
            content: Content::Span,
            captioned: Vec::new(),
        };
        return (node("table_cell", fields), source);
    }
    let mut fields = vec![("header", header.into())];
    let mut captioned = Vec::new();
    let content = match flat_blocks(blocks.iter().copied(), &mut captioned) {
        Some(Flat::One(inlines)) if !inlines.is_empty() => Content::Inlines(inlines),
        Some(Flat::Joined(inlines)) => {
            let originals = inlines.iter().map(|inline| match inline {
                Cow::Borrowed(original) => Some(*original),
                Cow::Owned(_) => None,
            });
            let originals = originals.collect();
            let copies = inlines.into_iter().map(Cow::into_owned).collect();
            let paragraph = node("cell_paragraph", vec![("children", copies)]);
            fields.push(("children", vec![paragraph].into()));
            Content::Joined(originals)
        }
        _ => {
            captioned.clear();
            Content::Blocks(blocks)
        }
    };
    let source = Source {
        item,
        content,
        captioned,
    };
    (node("table_cell", fields), source)
}

/// The inline nodes of a flat cell: a list of the list table, or several with the texts made between them.
enum Flat<'v> {
    One(&'v [Value]),
    Joined(Vec<Cow<'v, Value>>),
}

impl<'v> Flat<'v> {
    fn is_empty(&self) -> bool {
        match self {
            Self::One(inlines) => inlines.is_empty(),
            Self::Joined(inlines) => inlines.is_empty(),
        }
    }

    fn into_joined(self) -> Vec<Cow<'v, Value>> {
        match self {
            Self::One(inlines) => inlines.iter().map(Cow::Borrowed).collect(),
            Self::Joined(inlines) => inlines,
        }
    }

    /// This and `next` with a space between, where both have content.
    fn joined(self, next: Self) -> Self {
        if self.is_empty() {
            next
        } else if next.is_empty() {
            self
        } else {
            self.then(next)
        }
    }

    fn then(self, next: Self) -> Self {
        let mut inlines = self.into_joined();
        inlines.push(Cow::Owned(text(" ")));
        inlines.extend(next.into_joined());
        Self::Joined(inlines)
    }
}

/// The blocks as one line, a caption behind its block; `captioned` takes the blocks that have one.
fn flat_blocks<'v>(
    blocks: impl IntoIterator<Item = &'v Value>,
    captioned: &mut Hosts<'v>,
) -> Option<Flat<'v>> {
    let mut inlines = Flat::One(&[]);
    for block in blocks {
        let caption = slot(block, "caption");
        if caption.is_some() {
            captioned.push(block);
        }
        inlines = inlines.joined(flat_block(block, captioned)?);
        if let Some(caption) = caption {
            inlines = inlines.joined(flat_blocks(children(caption), captioned)?);
        }
    }
    Some(inlines)
}

fn flat_list<'v>(block: &'v Value, captioned: &mut Hosts<'v>) -> Option<Flat<'v>> {
    let mut items = children(block)
        .iter()
        .map(|item| flat_blocks(children(item), captioned));
    let Some(first) = items.next() else {
        return Some(Flat::One(&[]));
    };
    items.try_fold(first?, |inlines, item| Some(inlines.then(item?)))
}

fn flat_block<'v>(block: &'v Value, captioned: &mut Hosts<'v>) -> Option<Flat<'v>> {
    match ty(block) {
        "paragraph" | "heading" => Some(Flat::One(children(block))),
        "code_block" => {
            let code = sv(block, "value").unwrap_or("");
            // The closing line ending writes no space before the next block of the cell, as 0.1.17.
            let code = code
                .strip_suffix("\r\n")
                .or_else(|| code.strip_suffix(['\r', '\n']))
                .unwrap_or(code);
            Some(Flat::Joined(vec![Cow::Owned(text(
                &code.replace("\r\n", " ").replace(['\r', '\n'], " "),
            ))]))
        }
        "list" => flat_list(block, captioned),
        "block_quote" | "div" | "section" => flat_blocks(children(block), captioned),
        _ => None,
    }
}

/// A list item that gives a cell, with the blocks of the cell.
struct Entry<'v> {
    item: &'v Value,
    blocks: Vec<&'v Value>,
}

/// The cells of a row: every list in it gives cells, and any other block
/// joins the cell before it (0.1.17).
fn row_entries(row: &Value) -> Option<Vec<Entry<'_>>> {
    let mut entries: Vec<Entry<'_>> = Vec::new();
    for block in children(row) {
        if ty(block) == "list" {
            entries.extend(children(block).iter().map(|item| Entry {
                item,
                blocks: children(item).iter().collect(),
            }));
        } else {
            entries.last_mut()?.blocks.push(block);
        }
    }
    (!entries.is_empty()).then_some(entries)
}

/// C2-X-076: the span mark of each cell of a row that joins another cell; a mark that joins nothing is text.
#[derive(Default)]
struct Joins {
    marks: Vec<Option<Mark>>,
    /// For each slot of the row, whether the cell that covers it is one column wide.
    single: Vec<bool>,
}

impl Joins {
    fn of(entries: &[Entry<'_>], above: &[bool], starts_group: bool) -> Self {
        let mut joins = Self::default();
        for (column, entry) in entries.iter().enumerate() {
            let mark = span(entry.item, &entry.blocks).filter(|mark| match mark {
                Mark::Row => !starts_group && above.get(column) == Some(&true),
                Mark::Column => joins
                    .marks
                    .last()
                    .is_some_and(|&left| left != Some(Mark::Row)),
            });
            let widens = mark == Some(Mark::Column);
            if widens && let Some(left) = joins.single.last_mut() {
                *left = false;
            }
            joins.single.push(!widens);
            joins.marks.push(mark);
        }
        joins
    }
}

/// Whether each row starts a group: the head, a body or the foot, as the HTML renderer of the extension splits them.
fn group_starts(row_heads: &[bool], attrs: Option<&Value>) -> Vec<bool> {
    let rows = row_heads.len();
    let head = count(attrs, "header-rows").min(rows);
    let foot = rows - count(attrs, "footer-rows").min(rows - head);
    let mut has_data = false;
    row_heads
        .iter()
        .enumerate()
        .map(|(index, &row_head)| {
            let starts_body = index > head && index < foot && row_head && has_data;
            if index >= head {
                has_data = !row_head || (has_data && !starts_body);
            }
            index == 0 || index == head || index == foot || starts_body
        })
        .collect()
}

/// The rows of the table and its width; `None` where `outer` is no list of row lists.
struct Rows<'a> {
    values: Vec<Value>,
    width: usize,
    sources: Vec<Vec<Source<'a>>>,
}

fn rows_of<'a>(outer: &'a Value, attrs: Option<&Value>) -> Option<Rows<'a>> {
    if ty(outer) != "list" || children(outer).is_empty() {
        return None;
    }
    let grid: Vec<_> = children(outer)
        .iter()
        .map(row_entries)
        .collect::<Option<_>>()?;
    let (head_rows, head_cols) = (count(attrs, "header-rows"), count(attrs, "header-cols"));
    let row_heads: Vec<bool> = grid
        .iter()
        .map(|entries| {
            let first = entries.first().and_then(|entry| entry.item.get("attrs"));
            value(first, "header-row").is_some()
        })
        .collect();
    let starts = group_starts(&row_heads, attrs);
    let mut rows = Vec::new();
    let mut sources = Vec::new();
    let mut width = 0;
    let mut above = Vec::new();
    for (index, ((entries, row_head), starts_group)) in
        grid.into_iter().zip(row_heads).zip(starts).enumerate()
    {
        width = width.max(entries.len());
        let joins = Joins::of(&entries, &above, starts_group);
        above = joins.single;
        let row_head = index < head_rows || row_head;
        let (cells, read): (Vec<_>, Vec<_>) = entries
            .into_iter()
            .zip(joins.marks)
            .enumerate()
            .map(|(column, (entry, mark))| {
                let header = row_head
                    || column < head_cols
                    || value(entry.item.get("attrs"), "header").is_some();
                cell(entry, header, mark)
            })
            .unzip();
        rows.push(node("table_row", vec![("children", cells.into())]));
        sources.push(read);
    }
    Some(Rows {
        values: rows,
        width,
        sources,
    })
}

/// C2-X-076: the rows `header-rows` counts are the head, so a row of joining span marks there is a header row.
fn sections(mut head: Vec<Value>, head_rows: usize) -> Value {
    let body = head.split_off(head_rows.min(head.len()));
    [("table_head", head), ("table_body", body)]
        .into_iter()
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(kind, rows)| node(kind, vec![("children", rows.into())]))
        .collect()
}

/// A made table and what each of its cells is read from.
pub(super) struct Converted<'a> {
    pub table: &'a Value,
    pub sources: Vec<Vec<Source<'a>>>,
    /// Made for a cell of another one.
    pub nested: bool,
    title: &'a [Value],
}

impl<'a> Converted<'a> {
    /// The nodes that those of `copies` in the table were copied from, by the copy.
    pub fn originals(&self, copies: &HashSet<NodeId<'a>>) -> HashMap<NodeId<'a>, NodeId<'a>> {
        let mut found = HashMap::new();
        self.each_copy(&mut |copy, original| {
            if copies.contains(&copy) {
                found.insert(copy, original);
            }
        });
        found
    }

    /// Visits each node of the table that is a copy, with the one it was copied from.
    pub fn each_copy(&self, visit: &mut impl FnMut(NodeId<'a>, NodeId<'a>)) {
        let caption = self.table.pointer("/caption/children/0");
        let titles = caption.map_or(&[][..], children);
        for (copy, original) in titles.iter().zip(self.title) {
            pair(copy, original, visit);
        }
        let rows = children(self.table).iter().flat_map(children);
        for (row, sources) in rows.zip(&self.sources) {
            for (cell, source) in children(row).iter().zip(sources) {
                let Content::Joined(originals) = &source.content else {
                    continue;
                };
                let copied = children(cell).first().map_or(&[][..], children);
                for (copy, original) in copied.iter().zip(originals) {
                    if let Some(original) = original {
                        pair(copy, original, visit);
                    }
                }
            }
        }
    }
}

/// `copy` is a clone of `original`.
fn pair<'a>(copy: &'a Value, original: &'a Value, visit: &mut impl FnMut(NodeId<'a>, NodeId<'a>)) {
    match (copy, original) {
        (Value::Array(copy), Value::Array(original)) => {
            for (copy, original) in copy.iter().zip(original) {
                pair(copy, original, visit);
            }
        }
        (Value::Object(fields), Value::Object(originals)) => {
            visit(NodeId::of(copy), NodeId::of(original));
            for ((name, copy), original) in fields.iter().zip(originals.values()) {
                if name != "pos" && name != "attrs" {
                    pair(copy, original, visit);
                }
            }
        }
        _ => {}
    }
}

fn grid_table<'a>(
    x: &mut Exporter<'a>,
    outer: &'a Value,
    attrs: Option<&Value>,
    title: &'a [Value],
) -> Option<Converted<'a>> {
    let Rows {
        values: rows,
        width,
        sources,
    } = rows_of(outer, attrs)?;
    let aligns: Vec<&str> = value(attrs, "aligns")
        .map(|a| a.split(',').collect())
        .unwrap_or_default();
    let columns: Vec<Value> = (0..width)
        .map(
            |index| match aligns.get(index).copied().and_then(alignment) {
                Some(align) => node("table_column", vec![("align", align.into())]),
                None => node("table_column", Vec::new()),
            },
        )
        .collect();
    let mut fields = vec![
        ("columns", Value::Array(columns)),
        ("children", sections(rows, count(attrs, "header-rows"))),
    ];
    if !title.is_empty() {
        let paragraph = node("paragraph", vec![("children", title.to_vec().into())]);
        fields.push((
            "caption",
            node("caption", vec![("children", vec![paragraph].into())]),
        ));
    }
    let converted = Converted {
        table: x.made.alloc(node("table", fields)),
        sources,
        nested: x.converting.is_some(),
        title,
    };
    x.copy_definitions(&converted);
    Some(converted)
}

/// The caption and the label of a recognized list table, which its fallback does not hold; `None` for any other node.
pub(super) fn list_table_title<T: JsonTree>(node: &T) -> Option<(&[T], Option<&str>)> {
    let text = |key| node.field(key).and_then(T::string);
    if text("name") != Some("carve.listTable") || text("version") != Some("1") {
        return None;
    }
    let caption = node.field("slots").and_then(|slots| slots.field("caption"));
    let label = node.field("props").and_then(|props| props.field("label"));
    Some((
        caption.and_then(T::items).unwrap_or_default(),
        label.and_then(T::string),
    ))
}

/// The table a recognized list table writes as; `None` for any other node.
pub(super) fn list_table_as_table<'v>(
    x: &mut Exporter<'v>,
    node: &'v Value,
) -> Option<Converted<'v>> {
    if sv(node, "name") != Some("carve.listTable") || sv(node, "version") != Some("1") {
        return None;
    }
    let slots = node.get("slots")?;
    grid_table(
        x,
        slots.pointer("/rows/0")?,
        node.get("attrs"),
        list(slots, "caption"),
    )
}

/// The list that [`list_table_as_table`] or [`list_table_div_as_table`] makes a table of, without making it: each row has
/// cells and starts with a list.
pub(super) fn list_table_rows(node: &Value) -> Option<NodeId<'_>> {
    let outer = if ty(node) == "block_extension" {
        let named = sv(node, "name") == Some("carve.listTable") && sv(node, "version") == Some("1");
        node.pointer("/slots/rows/0").filter(|_| named)?
    } else {
        let named = node.pointer("/attrs/classes/0")?;
        let [outer] = children(node) else { return None };
        (named == "list-table").then_some(outer)?
    };
    let rows = children(outer);
    let is_grid = ty(outer) == "list"
        && !rows.is_empty()
        && rows.iter().all(|row| {
            let mut found = false;
            let mut blocks = children(row).iter();
            blocks.all(|block| {
                let is_list = ty(block) == "list";
                found |= is_list && !children(block).is_empty();
                found || is_list
            }) && found
        });
    is_grid.then(|| NodeId::of(outer))
}

/// A div named `list-table` (C2-W-039) that the extension did not claim, read
/// as 0.1.17 read it: a row may hold several lists, which C2-X-078 leaves a core div.
pub(super) fn list_table_div_as_table<'v>(
    x: &mut Exporter<'v>,
    node: &'v Value,
) -> Option<Converted<'v>> {
    list_table_rows(node)?;
    let [outer] = children(node) else { return None };
    grid_table(x, outer, node.get("attrs"), list(node, "title"))
}
