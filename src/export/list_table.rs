//! A recognized `carve.listTable` extension as the table the Markdown writer
//! already handles (carve#2392, carve-js#5829).

use super::common::{children, list, sv, ty};
use super::places::At;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

const MAX_COUNT: usize = 10_000;

fn value<'v>(attrs: Option<&'v Value>, key: &str) -> Option<&'v str> {
    attrs?
        .get("keyValues")?
        .as_array()?
        .iter()
        .find(|kv| kv.get(0).and_then(Value::as_str) == Some(key))?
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

/// A cell is a span mark only as the bare `^` or `<`; an escaped `\^` spans
/// two source bytes and stays text.
fn span(item: &Value, blocks: &[&Value]) -> Option<&'static str> {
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
        Some("^") => Some("rowspan"),
        Some("<") => Some("colspan"),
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

fn cell<'a>(item: &'a Value, blocks: &[&Value], header: bool) -> (Value, Option<&'a Value>) {
    if let Some(mark) = span(item, blocks) {
        return (
            node(
                "table_cell",
                vec![
                    ("header", false.into()),
                    ("span", mark.into()),
                    ("children", Value::Array(Vec::new())),
                ],
            ),
            Some(item),
        );
    }
    (
        node(
            "table_cell",
            vec![("header", header.into()), ("children", flat_cell(blocks))],
        ),
        None,
    )
}

/// The inline nodes of a flat cell: those of the list table, and the texts made for the cell.
type Inlines<'v> = Vec<Cow<'v, Value>>;

fn flat_blocks<'v>(blocks: impl IntoIterator<Item = &'v Value>) -> Option<Inlines<'v>> {
    let mut inlines = Vec::new();
    for block in blocks {
        let part = flat_block(block)?;
        if part.is_empty() {
            continue;
        }
        if !inlines.is_empty() {
            inlines.push(Cow::Owned(text(" ")));
        }
        inlines.extend(part);
    }
    Some(inlines)
}

fn flat_list(block: &Value) -> Option<Inlines<'_>> {
    let mut inlines = Vec::new();
    for (index, item) in children(block).iter().enumerate() {
        let part = flat_blocks(children(item))?;
        if index > 0 {
            inlines.push(Cow::Owned(text(" ")));
        }
        inlines.extend(part);
    }
    Some(inlines)
}

fn flat_block(block: &Value) -> Option<Inlines<'_>> {
    match ty(block) {
        "paragraph" | "heading" => Some(children(block).iter().map(Cow::Borrowed).collect()),
        "code_block" => {
            let code = sv(block, "value").unwrap_or("");
            // The closing line ending writes no space before the next block of the cell, as 0.1.17.
            let code = code
                .strip_suffix("\r\n")
                .or_else(|| code.strip_suffix(['\r', '\n']))
                .unwrap_or(code);
            Some(vec![Cow::Owned(text(
                &code.replace("\r\n", " ").replace(['\r', '\n'], " "),
            ))])
        }
        "list" => flat_list(block),
        "block_quote" | "div" | "section" => flat_blocks(children(block)),
        _ => None,
    }
}

/// The content of the cell of `blocks` as one paragraph, or `None` where it stays blocks.
fn flat_inlines<'v>(blocks: &[&'v Value]) -> Option<Inlines<'v>> {
    flat_blocks(blocks.iter().copied()).filter(|inlines| !inlines.is_empty())
}

fn flat_cell(blocks: &[&Value]) -> Value {
    let Some(inlines) = flat_inlines(blocks) else {
        return Value::Array(blocks.iter().copied().cloned().collect());
    };
    let inlines = inlines.into_iter().map(Cow::into_owned);
    Value::Array(vec![node(
        "cell_paragraph",
        vec![("children", Value::Array(inlines.collect()))],
    )])
}

/// The cells of a row: every list in it gives cells, and any other block
/// joins the cell before it (0.1.17).
fn row_entries(row: &Value) -> Option<Vec<(&Value, Vec<&Value>)>> {
    let mut entries = Vec::new();
    for block in children(row) {
        if ty(block) == "list" {
            entries.extend(
                children(block)
                    .iter()
                    .map(|item| (item, children(item).iter().collect::<Vec<_>>())),
            );
        } else {
            entries.last_mut()?.1.push(block);
        }
    }
    (!entries.is_empty()).then_some(entries)
}

/// The rows of the table and its width; `None` where `outer` is no list of row lists.
struct Rows<'a> {
    values: Vec<Value>,
    width: usize,
    span_sources: Vec<Vec<Option<&'a Value>>>,
    items: Vec<Vec<At>>,
}

fn rows_of<'a>(outer: &'a Value, attrs: Option<&Value>) -> Option<Rows<'a>> {
    if ty(outer) != "list" || children(outer).is_empty() {
        return None;
    }
    let (head_rows, head_cols) = (count(attrs, "header-rows"), count(attrs, "header-cols"));
    let mut rows = Vec::new();
    let mut span_sources = Vec::new();
    let mut items = Vec::new();
    let mut width = 0;
    for (index, row) in children(outer).iter().enumerate() {
        let entries = row_entries(row)?;
        width = width.max(entries.len());
        let first = entries.first().and_then(|(item, _)| item.get("attrs"));
        let row_head = index < head_rows || value(first, "header-row").is_some();
        let (cells, sources): (Vec<_>, Vec<_>) = entries
            .iter()
            .enumerate()
            .map(|(column, (item, blocks))| {
                let header =
                    row_head || column < head_cols || value(item.get("attrs"), "header").is_some();
                cell(item, blocks, header)
            })
            .unzip();
        rows.push(node("table_row", vec![("children", Value::Array(cells))]));
        span_sources.push(sources);
        items.push(
            entries
                .iter()
                .map(|(item, _)| std::ptr::from_ref(*item))
                .collect(),
        );
    }
    Some(Rows {
        values: rows,
        width,
        span_sources,
        items,
    })
}

/// A temporary table and the original list items of its span mark cells and of all cells.
pub(super) struct Converted<'a> {
    pub table: Value,
    pub span_sources: Vec<Vec<Option<&'a Value>>>,
    pub items: Vec<Vec<At>>,
    outer: &'a Value,
    title: &'a [Value],
}

impl Converted<'_> {
    /// The nodes that those of `copies` in the table were copied from, by the address of the copy.
    pub fn originals(&self, copies: &HashSet<At>) -> HashMap<At, At> {
        let mut found = HashMap::new();
        let caption = self.table.pointer("/caption/children/0");
        let titles = caption.map_or(&[][..], children);
        for (copy, original) in titles.iter().zip(self.title) {
            pair(copy, original, copies, &mut found);
        }
        let rows = self.table.pointer("/children/0").map_or(&[][..], children);
        for (row, original) in rows.iter().zip(children(self.outer)) {
            let entries = row_entries(original).unwrap_or_default();
            for (cell, (_, blocks)) in children(row).iter().zip(entries) {
                let Some(inlines) = flat_inlines(&blocks) else {
                    for (copy, block) in children(cell).iter().zip(blocks) {
                        pair(copy, block, copies, &mut found);
                    }
                    continue;
                };
                let copied = children(cell).first().map_or(&[][..], children);
                for (copy, inline) in copied.iter().zip(inlines) {
                    if let Cow::Borrowed(original) = inline {
                        pair(copy, original, copies, &mut found);
                    }
                }
            }
        }
        found
    }
}

/// `copy` is a clone of `original`.
fn pair(copy: &Value, original: &Value, copies: &HashSet<At>, found: &mut HashMap<At, At>) {
    if copies.contains(&std::ptr::from_ref(copy)) {
        found.insert(copy, original);
    }
    if let Some((copy, original)) = copy.as_array().zip(original.as_array()) {
        for (copy, original) in copy.iter().zip(original) {
            pair(copy, original, copies, found);
        }
    } else if let Some((copy, original)) = copy.as_object().zip(original.as_object()) {
        for (copy, original) in copy.values().zip(original.values()) {
            pair(copy, original, copies, found);
        }
    }
}

fn grid_table<'a>(
    outer: &'a Value,
    attrs: Option<&Value>,
    title: &'a [Value],
) -> Option<Converted<'a>> {
    let Rows {
        values: rows,
        width,
        span_sources,
        items,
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
    let body = node("table_body", vec![("children", Value::Array(rows))]);
    let mut fields = vec![
        ("columns", Value::Array(columns)),
        ("children", Value::Array(vec![body])),
    ];
    if !title.is_empty() {
        let paragraph = node(
            "paragraph",
            vec![("children", Value::Array(title.to_vec()))],
        );
        fields.push((
            "caption",
            node("caption", vec![("children", Value::Array(vec![paragraph]))]),
        ));
    }
    Some(Converted {
        table: node("table", fields),
        span_sources,
        items,
        outer,
        title,
    })
}

/// The table a recognized list table writes as; `None` for any other node.
pub(super) fn list_table_as_table(node: &Value) -> Option<Converted<'_>> {
    if sv(node, "name") != Some("carve.listTable") || sv(node, "version") != Some("1") {
        return None;
    }
    let slots = node.get("slots")?;
    grid_table(
        slots.pointer("/rows/0")?,
        node.get("attrs"),
        list(slots, "caption"),
    )
}

/// Whether [`list_table_div_as_table`] gives a table, without making it: each row has cells and starts with a list.
pub(super) fn is_list_table_div(node: &Value) -> bool {
    let named = node.pointer("/attrs/classes/0");
    let [outer] = children(node) else {
        return false;
    };
    named.is_some_and(|name| name == "list-table")
        && ty(outer) == "list"
        && !children(outer).is_empty()
        && children(outer).iter().all(|row| {
            let mut found = false;
            let mut blocks = children(row).iter();
            blocks.all(|block| {
                let is_list = ty(block) == "list";
                found |= is_list && !children(block).is_empty();
                found || is_list
            }) && found
        })
}

/// A div named `list-table` (C2-W-039) that the extension did not claim, read
/// as 0.1.17 read it: a row may hold several lists, which C2-X-078 leaves a core div.
pub(super) fn list_table_div_as_table(node: &Value) -> Option<Converted<'_>> {
    if !is_list_table_div(node) {
        return None;
    }
    let [outer] = children(node) else { return None };
    grid_table(outer, node.get("attrs"), list(node, "title"))
}
