//! Reattach content after a definition-first list item when Comrak ends the item early.

use comrak::nodes::{Node, NodeValue};

/// A paragraph indented under a definition-first item still belongs to that item
/// after blank lines in CommonMark and GFM.
pub(super) fn restore(root: Node<'_>, source: &str) {
    if !source.contains("]:") {
        return;
    }
    let lines: Vec<&str> = source.lines().collect();
    let parents: Vec<_> = root.descendants().collect();
    for parent in parents {
        let children: Vec<_> = parent.children().collect();
        for pair in children.windows(2) {
            let [list, paragraph] = pair else { continue };
            let Some(item) = detached_item(list, paragraph, &lines) else {
                continue;
            };
            let end = paragraph.data.borrow().sourcepos.end;
            item.append(paragraph);
            item.data.borrow_mut().sourcepos.end = end;
            let mut list_data = list.data.borrow_mut();
            list_data.sourcepos.end = end;
            if let NodeValue::List(value) = &mut list_data.value {
                value.tight = false;
            }
        }
    }
}

fn detached_item<'a>(list: Node<'a>, paragraph: Node<'a>, lines: &[&str]) -> Option<Node<'a>> {
    let list_data = list.data.borrow();
    let NodeValue::List(kind) = &list_data.value else {
        return None;
    };
    let item = list.last_child()?;
    if item.first_child().is_some()
        || !matches!(paragraph.data.borrow().value, NodeValue::Paragraph)
    {
        return None;
    }
    let item_line = item.data.borrow().sourcepos.start.line;
    let paragraph_pos = paragraph.data.borrow().sourcepos.start;
    if paragraph_pos.column < item.data.borrow().sourcepos.start.column + kind.padding
        || paragraph_pos.line <= item_line + 1
        || !lines
            .get(item_line..paragraph_pos.line - 1)?
            .iter()
            .all(|line| line.trim().is_empty())
    {
        return None;
    }
    let body = super::super::gfm::list_marker(super::super::gfm::source_content(
        lines.get(item_line - 1)?,
    ))?;
    let close = super::super::gfm::closing_bracket(body)?;
    (body.starts_with('[') && body.as_bytes().get(close + 1) == Some(&b':')).then_some(item)
}
