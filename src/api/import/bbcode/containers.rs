//! `BBCode` lists and tables, written as the HTML the shared import reads.

use super::{Item, Tag, blank_line, block, inline, is_block};

/// The largest ordered-list start the 0.2 writer spells.
const MAX_LIST_START: u32 = 999_999_999;

pub(super) fn is_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn list_start(value: &str) -> Option<u32> {
    value
        .parse::<u32>()
        .ok()
        .filter(|start| *start <= MAX_LIST_START)
}

fn is_tag(item: &Item, names: &[&str]) -> bool {
    matches!(item, Item::Tag(tag) if names.contains(&tag.name.as_str()))
}

/// Content of a list or table outside its items, rows or cells, written before
/// it so no text is lost (carve-js `outside`).
fn outside(children: &[Item], kept: &[&str], out: &mut String) {
    if children.iter().any(|item| !is_tag(item, kept)) {
        block(children.iter().filter(|item| !is_tag(item, kept)), out);
    }
}

/// The children of an item or a cell: blocks when one is a block or a blank
/// line splits the text, else inline text (carve-js `itemHasBlocks`).
fn content(children: &[Item], out: &mut String) {
    if children.iter().any(|item| match item {
        Item::Tag(tag) => is_block(&tag.name),
        Item::Text(text) => blank_line(text.trim()).is_some(),
    }) {
        block(children, out);
    } else {
        inline(children, out);
    }
}

/// `[list=X]` is ordered for any value: `a`, `A`, `i` and `I` name the type, a number the start.
pub(super) fn list(tag: &Tag, out: &mut String) {
    outside(&tag.children, &["*"], out);
    let items: Vec<&Tag> = tag
        .children
        .iter()
        .filter_map(|item| match item {
            Item::Tag(child) if child.name == "*" => Some(child),
            _ => None,
        })
        .collect();
    if items.is_empty() {
        return;
    }
    let value = tag.value.as_deref().filter(|value| !value.is_empty());
    match value {
        None => out.push_str("<ul>"),
        Some(value) => {
            out.push_str("<ol");
            if matches!(value, "a" | "A" | "i" | "I") {
                out.push_str(" type=\"");
                out.push_str(value);
                out.push('"');
            }
            if let Some(start) = list_start(value).filter(|&start| start != 1)
                && is_digits(value)
            {
                out.push_str(" start=\"");
                out.push_str(&start.to_string());
                out.push('"');
            }
            out.push('>');
        }
    }
    for item in items {
        out.push_str("<li>");
        content(&item.children, out);
        out.push_str("</li>");
    }
    out.push_str(if value.is_some() { "</ol>" } else { "</ul>" });
}

pub(super) fn table(tag: &Tag, out: &mut String) {
    outside(&tag.children, &["tr"], out);
    let rows: Vec<&Tag> = tag
        .children
        .iter()
        .filter_map(|item| match item {
            Item::Tag(row) if row.name == "tr" => Some(row),
            _ => None,
        })
        .collect();
    for row in &rows {
        outside(&row.children, &["td", "th"], out);
    }
    if !rows.iter().any(|row| row.children.iter().any(is_cell)) {
        return;
    }
    out.push_str("<table>");
    for row in rows {
        out.push_str("<tr>");
        for cell in &row.children {
            if let Item::Tag(cell) = cell
                && is_cell_tag(cell)
            {
                out.push('<');
                out.push_str(&cell.name);
                out.push('>');
                content(&cell.children, out);
                out.push_str("</");
                out.push_str(&cell.name);
                out.push('>');
            }
        }
        out.push_str("</tr>");
    }
    out.push_str("</table>");
}

fn is_cell_tag(tag: &Tag) -> bool {
    matches!(tag.name.as_str(), "th" | "td")
}

fn is_cell(item: &Item) -> bool {
    matches!(item, Item::Tag(tag) if is_cell_tag(tag))
}
