//! `listTable` (carve-js#5070): `::: list-table`, a nested bullet list
//! written as a table.

use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::extension::places::{InPlace, PlaceRenderer, Places, fallback, slot};
use crate::api::{Attribute, Channel, Element, Error, Extension, Output, RenderContext};
use crate::ast::{self, Attrs, Node};
use crate::html::NodeOrigin;
use serde_json::{Value, json};

const MAX_ROWS: usize = 10_000;
const MAX_CELLS: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Left,
    Up,
}

struct Cell<'n, 'a> {
    item: &'n Node<'a>,
    mark: Option<Mark>,
    rowspan: usize,
    colspan: usize,
    skip: bool,
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

fn is(node: Option<&Value>, ty: &str) -> bool {
    node.and_then(|n| n.get("type")).and_then(Value::as_str) == Some(ty)
}

/// The cells of a row item: the items of its list. A row item that holds
/// anything beside its one list is no row (C2-X-078).
fn row_cells(row: &Value) -> Option<&[Value]> {
    let [list] = children(row) else { return None };
    if !is(Some(list), "list") {
        return None;
    }
    Some(children(list))
}

fn table_list(body: &[Value]) -> Option<&Value> {
    let [list] = body else { return None };
    if !is(Some(list), "list") {
        return None;
    }
    let rows = children(list);
    if rows.is_empty() || rows.len() > MAX_ROWS {
        return None;
    }
    let (mut total, mut width) = (0, 0);
    for row in rows {
        let cells = row_cells(row)?.len();
        total += cells;
        width = width.max(cells);
        if total > MAX_CELLS || width * rows.len() > MAX_CELLS {
            return None;
        }
    }
    Some(list)
}

fn claim(claim: &Claim<'_>) -> Option<Value> {
    if claim.form != Form::Div {
        return None;
    }
    let body = children(claim.json);
    let list = table_list(body)?;
    let title = claim
        .json
        .get("title")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let mut node = json!({
        "type": "block_extension",
        "name": "carve.listTable",
        "version": "1",
        "children": [],
        "slots": {"rows": [list], "caption": title},
        "fallback": body,
    });
    if let Some(label) = claim.json.get("groupLabel")
        && let Some(map) = node.as_object_mut()
    {
        map.insert("props".into(), json!({ "label": label }));
    }
    Some(node)
}

/// `Number(value)` for the decimal forms a count is written in.
#[allow(clippy::cast_precision_loss)]
fn js_number(value: &str) -> Option<f64> {
    let t = value.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() {
        return Some(0.0);
    }
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let (Some(head), Some(digits)) = (t.get(..2), t.get(2..))
            && !digits.is_empty()
            && head.eq_ignore_ascii_case(prefix)
        {
            return u64::from_str_radix(digits, radix).ok().map(|n| n as f64);
        }
    }
    if t.bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return t.parse::<f64>().ok();
    }
    None
}

fn mark(item: &Node<'_>) -> Option<Mark> {
    if item.attrs().is_some() {
        return None;
    }
    let Node::ListItem(item) = item else {
        return None;
    };
    let [Node::Paragraph(para)] = &*item.children else {
        return None;
    };
    let [Node::Text(text)] = &*para.children else {
        return None;
    };
    match text.value.trim() {
        "<" => Some(Mark::Left),
        "^" => Some(Mark::Up),
        _ => None,
    }
}

fn body_boundaries(row_heads: &[bool], start: usize, end: usize) -> Vec<usize> {
    let mut boundaries = vec![start];
    let mut has_data = false;
    for (row, &head) in row_heads.iter().enumerate().take(end).skip(start) {
        if head && has_data {
            boundaries.push(row);
            has_data = false;
        }
        if !head {
            has_data = true;
        }
    }
    boundaries.push(end);
    boundaries
}

fn group_ids(count: usize, head: usize, foot: usize, boundaries: &[usize]) -> Vec<usize> {
    (0..count)
        .map(|row| {
            if row < head {
                0
            } else if row >= count - foot {
                boundaries.len()
            } else {
                boundaries
                    .iter()
                    .position(|&end| end > row)
                    .unwrap_or(usize::MAX)
            }
        })
        .collect()
}

/// Merges `<` cells into the cell on their left and `^` cells into the cell
/// above in the same row group. Every index is a row or cell already walked.
#[allow(clippy::indexing_slicing)]
fn resolve_spans(rows: &mut [Vec<Cell<'_, '_>>], groups: &[usize]) {
    let mut above: Vec<(usize, usize)> = Vec::new();
    for row in 0..rows.len() {
        let same_group = row > 0 && groups[row] == groups[row - 1];
        let mut current: Vec<(usize, usize)> = Vec::with_capacity(rows[row].len());
        for col in 0..rows[row].len() {
            // C2-X-076: a `<` whose left cell a row span covers from above joins nothing.
            let left = col.checked_sub(1).and_then(|c| {
                let covered = rows[row][c].mark == Some(Mark::Up) && current[c] != (row, c);
                (!covered).then(|| current[c])
            });
            let up = above.get(col).copied();
            let owner = match rows[row][col].mark {
                Some(Mark::Left) if left.is_some() => {
                    let (r, c) = left.unwrap_or((row, col));
                    rows[row][col].skip = true;
                    rows[r][c].colspan += 1;
                    (r, c)
                }
                Some(Mark::Up)
                    if same_group && up.is_some_and(|(r, c)| rows[r][c].colspan == 1) =>
                {
                    let (r, c) = up.unwrap_or((row, col));
                    rows[row][col].skip = true;
                    rows[r][c].rowspan += 1;
                    (r, c)
                }
                _ => (row, col),
            };
            current.push(owner);
        }
        above = current;
    }
}

struct Table<'s, 'n, 'a> {
    places: &'s Places<'n, 'a>,
    rows: Vec<Vec<Cell<'n, 'a>>>,
    row_heads: Vec<bool>,
    attrs: Option<&'n Attrs<'a>>,
    head: usize,
    head_cols: usize,
    width: usize,
}

fn attr<'a>(attrs: Option<&Attrs<'a>>, key: &str) -> Option<&'a str> {
    attrs.and_then(|attrs| attrs.get(key))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn count(attrs: Option<&Attrs<'_>>, key: &str) -> usize {
    attr(attrs, key)
        .and_then(js_number)
        .filter(|n| n.fract() == 0.0 && (0.0..=10_000.0).contains(n))
        .map_or(0, |n| n as usize)
}

/// A cell's own alignment, as C2-H-015 reads `align`.
fn own_alignment(value: Option<&str>, allowed: &[&'static str]) -> Option<&'static str> {
    let folded = value?
        .trim_matches(|c: char| c.is_ascii_whitespace())
        .to_ascii_lowercase();
    allowed.iter().copied().find(|a| *a == folded)
}

const CELL_KEYS: &[&str] = &[
    "rowspan",
    "colspan",
    "scope",
    "header",
    "header-row",
    "align",
    "valign",
];
const TABLE_KEYS: &[&str] = &[
    "header-rows",
    "header-cols",
    "footer-rows",
    "aligns",
    "valigns",
    "widths",
];

fn author_attrs(
    node: &Node<'_>,
    drop: &[&str],
    omit_source_line: bool,
    cx: &RenderContext<'_>,
) -> Vec<Attribute> {
    let mut attrs = RenderContext::authored_attributes(node);
    attrs.retain(|a| {
        !(drop.iter().any(|k| a.name.eq_ignore_ascii_case(k))
            || omit_source_line && cx.source_lines() && a.name == "data-source-line")
    });
    attrs
}

fn source_attrs(node: Option<&Node<'_>>, cx: &RenderContext<'_>) -> Vec<Attribute> {
    if !cx.source_lines() {
        return Vec::new();
    }
    node.and_then(Node::pos)
        .map(|pos| {
            vec![Attribute::new(
                "data-source-line",
                pos.start_line.to_string(),
            )]
        })
        .unwrap_or_default()
}

fn style_after(attrs: &mut Vec<Attribute>, declarations: &[String]) {
    if declarations.is_empty() {
        return;
    }
    let suffix = declarations.join(" ");
    if let Some(style) = attrs
        .iter_mut()
        .find(|a| a.name.eq_ignore_ascii_case("style"))
    {
        if let crate::api::AttributeValue::Text(value) = &mut style.value {
            *value = value.trim().to_string();
            if !value.is_empty() {
                value.push_str(if value.ends_with(';') { " " } else { "; " });
            }
            value.push_str(&suffix);
        }
    } else {
        attrs.push(Attribute::new("style", suffix));
    }
}

impl<'n, 'a> Table<'_, 'n, 'a> {
    fn cell_content(&self, item: &'n Node<'a>, cx: &RenderContext<'_>) -> Output {
        let Node::ListItem(item) = item else {
            return Output::fragment([]);
        };
        if let [Node::Paragraph(para)] = &*item.children {
            return self.places.inlines(para.children);
        }
        let blocks = item.children.iter().enumerate();
        Output::fragment(blocks.flat_map(|(at, node)| {
            let line = (at > 0).then(|| Output::text("\n"));
            let one = std::slice::from_ref(node);
            let block = self.places.blocks(one, Some(cx.block_depth()));
            line.into_iter().chain([block])
        }))
    }

    fn cell_style(&self, cell: &Cell<'n, 'a>, col: usize) -> Vec<String> {
        use crate::ast::TableColumnAlign;
        use crate::tree::table::{column_list, valigns_entry};
        let aligns = attr(self.attrs, "aligns")
            .and_then(|v| column_list(v, TableColumnAlign::from_name))
            .unwrap_or_default();
        let valigns = attr(self.attrs, "valigns")
            .and_then(|v| column_list(v, valigns_entry))
            .unwrap_or_default();
        let own = cell.item.attrs();
        let h = own_alignment(attr(own, "align"), &["left", "right", "center"])
            .or_else(|| aligns.get(col).map(|a| a.as_str()));
        let v = own_alignment(
            attr(own, "valign"),
            &["top", "middle", "bottom", "baseline"],
        )
        .or_else(|| valigns.get(col).map(|v| v.as_str()));
        h.map(|h| format!("text-align: {h};"))
            .into_iter()
            .chain(v.map(|v| format!("vertical-align: {v};")))
            .collect()
    }

    fn cell(&self, cell: &Cell<'n, 'a>, col: usize, row: usize, cx: &RenderContext<'_>) -> Option<Output> {
        if cell.skip {
            return None;
        }
        let own = cell.item.attrs();
        let row_head = self.row_heads.get(row).copied().unwrap_or(false);
        let heading =
            row < self.head || row_head || col < self.head_cols || attr(own, "header").is_some();
        let mut attrs = Vec::new();
        if heading {
            attrs.push(Attribute::new(
                "scope",
                if row < self.head || row_head {
                    "col"
                } else {
                    "row"
                },
            ));
        }
        if cell.rowspan > 1 {
            attrs.push(Attribute::new("rowspan", cell.rowspan.to_string()));
        }
        if cell.colspan > 1 {
            attrs.push(Attribute::new("colspan", cell.colspan.to_string()));
        }
        let mut authored = author_attrs(cell.item, CELL_KEYS, false, cx);
        style_after(&mut authored, &self.cell_style(cell, col));
        attrs.extend(authored);
        Some(
            Element::new(if heading { "th" } else { "td" })
                .with_attributes(attrs)
                .with_child(self.cell_content(cell.item, cx))
                .into(),
        )
    }

    fn row(&self, row: usize, cx: &RenderContext<'_>) -> Output {
        let Some(cells) = self.rows.get(row) else {
            return Output::fragment([]);
        };
        let content = cells
            .iter()
            .enumerate()
            .filter_map(|(col, cell)| self.cell(cell, col, row, cx))
            .chain((cells.len()..self.width).map(|_| Element::new("td").into()));
        Element::new("tr")
            .with_attributes(source_attrs(cells.first().map(|c| c.item), cx))
            .with_children(content)
            .into()
    }

    fn group(
        &self,
        start: usize,
        end: usize,
        name: &str,
        cx: &RenderContext<'_>,
    ) -> Option<Output> {
        if start >= end {
            return None;
        }
        let mut children = Vec::new();
        for row in start..end {
            children.push(Output::text(format!(
                "\n{}    ",
                "  ".repeat(cx.block_depth())
            )));
            children.push(self.row(row, cx));
        }
        children.push(Output::text(format!(
            "\n{}  ",
            "  ".repeat(cx.block_depth())
        )));
        Some(
            Element::new(name)
                .with_attributes(source_attrs(
                    self.rows
                        .get(start)
                        .and_then(|r| r.first())
                        .map(|c| c.item),
                    cx,
                ))
                .with_children(children)
                .into(),
        )
    }
}

fn columns(attrs: Option<&Attrs<'_>>, count: usize, cx: &RenderContext<'_>) -> Option<Output> {
    let widths = attr(attrs, "widths")
        .and_then(|v| crate::tree::table::column_list(v, crate::tree::table::width))?;
    if count == 0 {
        return None;
    }
    let mut children = Vec::new();
    for at in 0..count {
        children.push(Output::text(format!(
            "\n{}    ",
            "  ".repeat(cx.block_depth())
        )));
        let mut col = Element::new("col");
        if let Some(&width) = widths.get(at) {
            col = col.with_attribute("style", format!("width: {}%;", crate::html::percent(width)));
        }
        children.push(col.into());
    }
    children.push(Output::text(format!(
        "\n{}  ",
        "  ".repeat(cx.block_depth())
    )));
    Some(Element::new("colgroup").with_children(children).into())
}

fn row_items<'n, 'a>(row: &'n Node<'a>) -> Option<&'n [Node<'a>]> {
    let Node::ListItem(row) = row else {
        return None;
    };
    let [Node::List(list)] = &*row.children else {
        return None;
    };
    Some(list.children)
}

type Rows<'n, 'a> = Vec<Vec<Cell<'n, 'a>>>;

fn extract<'n, 'a>(list: &'n Node<'a>) -> Option<(Rows<'n, 'a>, Vec<bool>)> {
    let Node::List(list) = list else {
        return None;
    };
    let mut rows = Vec::new();
    let mut row_heads = Vec::new();
    for row in &*list.children {
        let items = row_items(row)?;
        row_heads.push(attr(items.first().and_then(Node::attrs), "header-row").is_some());
        let cells = items.iter().map(|item| Cell {
            mark: mark(item),
            item,
            rowspan: 1,
            colspan: 1,
            skip: false,
        });
        rows.push(cells.collect());
    }
    Some((rows, row_heads))
}

fn table_children<'n, 'a>(
    table: &Table<'_, 'n, 'a>,
    caption: &'n [Node<'a>],
    boundaries: &[usize],
    body_end: usize,
    cx: &RenderContext<'_>,
) -> Vec<Output> {
    let indent = "  ".repeat(cx.block_depth());
    let mut children = Vec::new();
    if !caption.is_empty() {
        children.push(Output::text(format!("\n{indent}  ")));
        children.push(
            Element::new("caption")
                .with_child(table.places.inlines(caption))
                .into(),
        );
    }
    if let Some(cols) = columns(table.attrs, table.width, cx) {
        children.push(Output::text(format!("\n{indent}  ")));
        children.push(cols);
    }
    for (start, end, name) in std::iter::once((0, table.head, "thead"))
        .chain(boundaries.windows(2).filter_map(|p| {
            p.first()
                .zip(p.get(1))
                .map(|(&start, &end)| (start, end, "tbody"))
        }))
        .chain(std::iter::once((body_end, table.rows.len(), "tfoot")))
    {
        if let Some(group) = table.group(start, end, name, cx) {
            children.push(Output::text(format!("\n{indent}  ")));
            children.push(group);
        }
    }
    children.push(Output::text(format!("\n{indent}")));
    children
}

struct ListTable;

impl ListTable {
    fn table<'n, 'a>(
        node: &'n Node<'a>,
        extension: &ast::BlockExtension<'a>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Option<Output> {
        let list = slot(node, "rows")?.first()?;
        let (mut rows, row_heads) = extract(list)?;
        let attrs = node.attrs();
        let row_count = rows.len();
        let head = count(attrs, "header-rows").min(row_count);
        let foot = count(attrs, "footer-rows").min(row_count - head);
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let body_end = row_count - foot;
        let boundaries = body_boundaries(&row_heads, head, body_end);
        resolve_spans(&mut rows, &group_ids(row_count, head, foot, &boundaries));
        let table = Table {
            places,
            rows,
            row_heads,
            attrs,
            head,
            head_cols: count(attrs, "header-cols"),
            width,
        };
        let indent = "  ".repeat(cx.block_depth());
        let caption = slot(node, "caption").unwrap_or_default();
        let children = table_children(&table, caption, &boundaries, body_end, cx);
        let mut attrs = author_attrs(node, TABLE_KEYS, true, cx);
        attrs.extend(source_attrs(Some(node), cx));
        let table: Output = Element::new("table")
            .with_attributes(attrs)
            .with_children(children)
            .into();
        let label = extension
            .props
            .and_then(|p| p.get("label"))
            .and_then(Value::as_str);
        Some(match label.filter(|label| !label.is_empty()) {
            Some(label) => Output::fragment([
                Element::new("p")
                    .with_attribute("class", "div-label")
                    .with_child(Output::text(label))
                    .into(),
                Output::text(format!("\n{indent}")),
                table,
            ]),
            None => table,
        })
    }
}

impl PlaceRenderer for ListTable {
    fn render<'n, 'a>(
        &self,
        node: &'n ast::Node<'a>,
        _origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let Node::BlockExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "list table needs a block extension",
            ));
        };
        Ok(Self::table(node, extension, places, cx)
            .unwrap_or_else(|| places.blocks(fallback(node), None)))
    }
}

/// The options of [`list_table`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ListTableOptions {}

/// `::: list-table` with its renderer, in both channels.
#[must_use]
pub fn list_table(_options: ListTableOptions) -> Bundle {
    Bundle {
        extensions: vec![Extension {
            trusted_raw: false,
            declaration: declaration("carve.listTable", &["rows", "caption"]),
            renderers: vec![
                (Channel::Interactive, Box::new(InPlace(ListTable))),
                (Channel::BuildTime, Box::new(InPlace(ListTable))),
            ],
            transform: None,
        }],
        host: super::HostFields::default(),
        matchers: vec![Matcher {
            extension: "carve.listTable".into(),
            form: Form::Div,
            name: "list-table".into(),
            claimer: super::ClaimerSlot::Engine(Engine(claim)),
        }],
    }
}
