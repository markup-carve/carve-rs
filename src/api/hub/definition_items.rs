//! Reattach content after a definition-first list item when Comrak ends the item early.

use comrak::nodes::{Node, NodeValue};

/// A paragraph indented under a definition-first item still belongs to that item
/// after blank lines in `CommonMark` and GFM.
pub(super) fn restore(root: Node<'_>, source: &str) {
    if !source.contains("]:") {
        return;
    }
    let lines: Vec<&str> = source.lines().collect();
    let parents: Vec<_> = root.descendants().collect();
    for parent in parents {
        let children: Vec<_> = parent.children().collect();
        for (index, list) in children.iter().enumerate() {
            for block in children.iter().skip(index + 1) {
                if !block.parent().is_some_and(|p| std::ptr::eq(p, parent))
                    || !attach(list, block, &lines)
                {
                    break;
                }
            }
        }
    }
}

fn attach<'a>(list: Node<'a>, block: Node<'a>, lines: &[&str]) -> bool {
    let Some(item) = detached_item(list, block, lines) else {
        return false;
    };
    let end = block.data.borrow().sourcepos.end;
    item.append(block);
    item.data.borrow_mut().sourcepos.end = end;
    let mut list_data = list.data.borrow_mut();
    list_data.sourcepos.end = end;
    if let NodeValue::List(value) = &mut list_data.value {
        value.tight = false;
    }
    true
}

fn detached_item<'a>(list: Node<'a>, block: Node<'a>, lines: &[&str]) -> Option<Node<'a>> {
    let list_data = list.data.borrow();
    let NodeValue::List(kind) = &list_data.value else {
        return None;
    };
    let item = list.last_child()?;
    if !matches!(
        block.data.borrow().value,
        NodeValue::Paragraph | NodeValue::List(_)
    ) {
        return None;
    }
    let item_line = item.data.borrow().sourcepos.start.line;
    let block_pos = block.data.borrow().sourcepos.start;
    let previous_end = item.data.borrow().sourcepos.end.line;
    if block_pos.column < item.data.borrow().sourcepos.start.column + kind.padding
        || block_pos.line <= previous_end + 1
        || !lines
            .get(previous_end..block_pos.line - 1)?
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
