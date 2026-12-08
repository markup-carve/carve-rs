//! `BBCode` lists and tables, written as the HTML the shared import reads.

use super::{Item, Tag, block, inline, is_block};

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

pub(super) fn list(tag: &Tag, out: &mut String) {
    let value = tag.value.as_deref();
    let start = value.and_then(list_start);
    let ordered = start.is_some() || value.is_some_and(is_digits);
    if let Some(start) = start {
        out.push_str("<ol start=\"");
        out.push_str(&start.to_string());
        out.push_str("\">");
    } else {
        out.push_str(if ordered { "<ol>" } else { "<ul>" });
    }
    for item in &tag.children {
        if let Item::Tag(child) = item
            && child.name == "*"
        {
            out.push_str("<li>");
            if child
                .children
                .iter()
                .any(|item| matches!(item, Item::Tag(tag) if is_block(&tag.name)))
            {
                block(&child.children, out);
            } else {
                inline(&child.children, out);
            }
            out.push_str("</li>");
        }
    }
    out.push_str(if ordered { "</ol>" } else { "</ul>" });
}

pub(super) fn table(tag: &Tag, out: &mut String) {
    out.push_str("<table>");
    for row in &tag.children {
        if let Item::Tag(row) = row
            && row.name == "tr"
        {
            out.push_str("<tr>");
            for cell in &row.children {
                if let Item::Tag(cell) = cell
                    && matches!(cell.name.as_str(), "th" | "td")
                {
                    out.push('<');
                    out.push_str(&cell.name);
                    out.push('>');
                    if cell
                        .children
                        .iter()
                        .any(|item| matches!(item, Item::Tag(tag) if is_block(&tag.name)))
                    {
                        block(&cell.children, out);
                    } else {
                        inline(&cell.children, out);
                    }
                    out.push_str("</");
                    out.push_str(&cell.name);
                    out.push('>');
                }
            }
            out.push_str("</tr>");
        }
    }
    out.push_str("</table>");
}
