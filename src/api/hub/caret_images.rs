//! Comrak opens no image at `![^`, as cmark-gfm does not; the GFM and `CommonMark`
//! specifications read one there when the label names a definition (carve#7445).

use comrak::nodes::{AstNode, NodeValue};

pub(super) fn restore<'a>(root: &'a AstNode<'a>, read: &str) {
    if !read.contains("![^") {
        return;
    }
    let lines: Vec<&str> = read.lines().collect();
    let links: Vec<_> = root
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::Link(_)))
        .collect();
    for link in links {
        if follows_bang(link, &lines) && take_bang(link) {
            let mut data = link.data.borrow_mut();
            data.sourcepos.start.column -= 1;
            if let NodeValue::Link(target) = &data.value {
                data.value = NodeValue::Image(target.clone());
            }
        }
    }
}

/// Whether an unescaped `!` stands right before the `[^` of the link.
fn follows_bang<'a>(link: &'a AstNode<'a>, lines: &[&str]) -> bool {
    let start = link.data.borrow().sourcepos.start;
    let split = lines
        .get(start.line.saturating_sub(1))
        .and_then(|line| line.split_at_checked(start.column.saturating_sub(1)));
    split.is_some_and(|(before, after)| {
        after.starts_with("[^")
            && before.strip_suffix('!').is_some_and(|rest| {
                (rest.len() - rest.trim_end_matches('\\').len()).is_multiple_of(2)
            })
    })
}

/// Removes the `!` that the text before the link ends with.
fn take_bang<'a>(link: &'a AstNode<'a>) -> bool {
    let Some(previous) = link.previous_sibling() else {
        return false;
    };
    let mut data = previous.data.borrow_mut();
    let NodeValue::Text(text) = &mut data.value else {
        return false;
    };
    let Some(rest) = text.strip_suffix('!').map(str::to_owned) else {
        return false;
    };
    let empty = rest.is_empty();
    *text = rest.into();
    data.sourcepos.end.column = data.sourcepos.end.column.saturating_sub(1);
    drop(data);
    if empty {
        previous.detach();
    }
    true
}
