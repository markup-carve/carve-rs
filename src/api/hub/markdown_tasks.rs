//! Reference, scope and box tasks of a Markdown import, alerts, orphan thematic
//! breaks and paired abbreviation tags.

/// A box is read on a list item in any container (carve-js#6112), but only with
/// a space, `x` or `X` in the pair and a space or tab, then content, after it on
/// that line (carve-php#2366); comrak reads more. Otherwise the item keeps the pair as text.
pub(super) fn scope_task<'a>(
    arena: &'a comrak::Arena<'a>,
    item: comrak::nodes::Node<'a>,
    task: &comrak::nodes::NodeTaskItem,
    lines: &[&str],
) {
    use comrak::nodes::NodeValue;
    let at = task.symbol_sourcepos.start;
    let Some(line) = lines.get(at.line.saturating_sub(1)) else {
        return;
    };
    let bytes = line.as_bytes();
    let symbol = at.column.saturating_sub(1);
    if symbol == 0 || bytes.get(symbol - 1) != Some(&b'[') || bytes.get(symbol + 1) != Some(&b']') {
        return;
    }
    if box_shape(line, symbol - 1) {
        return;
    }
    let list = item
        .parent()
        .and_then(|parent| match &parent.data.borrow().value {
            NodeValue::List(list) => Some(list.clone()),
            _ => None,
        })
        .unwrap_or_default();
    item.data.borrow_mut().value = NodeValue::Item(list);
    literal_pair(arena, item, line, symbol - 1, at.line);
}

/// Runs before the assessments and the reference evidence, which read the box.
pub(super) fn reference_tasks(root: comrak::nodes::Node<'_>, read: &str, gfm: bool) {
    use comrak::nodes::NodeValue;
    if !gfm || !read.contains('[') {
        return;
    }
    let items: Vec<_> = root
        .descendants()
        .filter(|n| matches!(n.data.borrow().value, NodeValue::Item(_)))
        .collect();
    if items.is_empty() {
        return;
    }
    let lines: Vec<&str> = read.lines().collect();
    for item in items {
        reference_task(item, &lines);
    }
}

/// cmark-gfm reads the box before inlines, so a `[x]` that also names a link
/// definition is still a task box (carve#2273); comrak has made it a link.
pub(super) fn reference_task(item: comrak::nodes::Node<'_>, lines: &[&str]) {
    use comrak::nodes::NodeValue;
    let Some(link) = item
        .first_child()
        .filter(|p| matches!(p.data.borrow().value, NodeValue::Paragraph))
        .and_then(comrak::arena_tree::Node::first_child)
        .filter(|l| matches!(l.data.borrow().value, NodeValue::Link(_)))
    else {
        return;
    };
    let pos = link.data.borrow().sourcepos;
    let Some(line) = lines.get(pos.start.line.saturating_sub(1)) else {
        return;
    };
    let open = pos.start.column.saturating_sub(1);
    let shortcut = pos.end.line == pos.start.line && pos.end.column == pos.start.column + 2;
    if !shortcut || !box_shape(line, open) {
        return;
    }
    let symbol = line.as_bytes().get(open + 1).copied().unwrap_or(b' ');
    box_task(item, link, symbol, pos);
}

/// A `[ ]`, `[x]` or `[X]` at `open`, then a space or tab and more content.
pub(super) fn box_shape(line: &str, open: usize) -> bool {
    let bytes = line.as_bytes();
    bytes.get(open) == Some(&b'[')
        && matches!(bytes.get(open + 1), Some(b' ' | b'x' | b'X'))
        && bytes.get(open + 2) == Some(&b']')
        && matches!(bytes.get(open + 3), Some(b' ' | b'\t'))
        && line
            .get(open + 3..)
            .is_some_and(|rest| !rest.trim_matches([' ', '\t']).is_empty())
}

/// Turns `item` into the task item comrak reads when no definition matches.
pub(super) fn box_task<'a>(
    item: comrak::nodes::Node<'a>,
    link: comrak::nodes::Node<'a>,
    symbol: u8,
    pos: comrak::nodes::Sourcepos,
) {
    use comrak::nodes::{NodeTaskItem, NodeValue};
    if let Some(next) = link.next_sibling() {
        let mut data = next.data.borrow_mut();
        if let NodeValue::Text(text) = &mut data.value {
            *text = text.trim_start_matches([' ', '\t']).to_owned().into();
        }
    }
    link.detach();
    let mut symbol_sourcepos = pos;
    symbol_sourcepos.start.column += 1;
    symbol_sourcepos.end.column = symbol_sourcepos.start.column;
    let mut task = NodeTaskItem::new((symbol != b' ').then_some(char::from(symbol)));
    task.symbol_sourcepos = symbol_sourcepos;
    item.data.borrow_mut().value = NodeValue::TaskItem(task);
    if let Some(parent) = item.parent()
        && let NodeValue::List(list) = &mut parent.data.borrow_mut().value
    {
        list.is_task_list = true;
    }
}

/// Puts the pair comrak consumed, with what followed it on its line, back in
/// front of the item's first paragraph.
pub(super) fn literal_pair<'a>(
    arena: &'a comrak::Arena<'a>,
    item: comrak::nodes::Node<'a>,
    line: &str,
    open: usize,
    line_no: usize,
) {
    use comrak::nodes::NodeValue;
    let first = item
        .first_child()
        .filter(|child| matches!(child.data.borrow().value, NodeValue::Paragraph));
    let end = first
        .map(|p| p.data.borrow().sourcepos.start)
        .filter(|start| start.line == line_no && start.column > open + 3)
        .map_or(open + 3, |start| start.column - 1);
    let text = line.get(open..end).unwrap_or("[ ]").to_owned();
    let lead = arena.alloc(NodeValue::Text(text.into()).into());
    if let Some(paragraph) = first {
        paragraph.prepend(lead);
    } else {
        let paragraph = arena.alloc(NodeValue::Paragraph.into());
        paragraph.append(lead);
        item.prepend(paragraph);
    }
}

/// A hard break's spaces end the line; the spaces and tabs before them up to a
/// tab stay text, as GFM reads them and 0.1 kept them (carve#7027).
pub(super) fn tabbed_break<'a>(
    arena: &'a comrak::Arena<'a>,
    node: comrak::nodes::Node<'a>,
    lines: &[&str],
) {
    let line = node.data.borrow().sourcepos.start.line;
    let Some(before) = lines
        .get(line.saturating_sub(1))
        .map(|line| line.trim_end_matches(' '))
    else {
        return;
    };
    if !before.ends_with('\t') {
        return;
    }
    let kept = before.trim_end_matches([' ', '\t']);
    let tail = &before[kept.len()..];
    let text = comrak::nodes::NodeValue::Text(tail.to_owned().into());
    node.insert_before(arena.alloc(text.into()));
}

/// The 0.1 alert boundary (carve#7027): a top-level quote whose first line is
/// `>`, spaces or tabs, an unescaped `[!KIND]` and no hard break, with a later
/// line that holds content.
pub(super) fn alert_eligible(node: comrak::nodes::Node<'_>, lines: &[&str]) -> bool {
    let top_level = node.parent().is_some_and(|parent| {
        matches!(
            parent.data.borrow().value,
            comrak::nodes::NodeValue::Document
        )
    });
    if !top_level {
        return false;
    }
    let pos = node.data.borrow().sourcepos;
    let line = lines.get(pos.start.line.saturating_sub(1));
    // A quote an earlier alert lifted to the top still stands inside that quote in the source.
    if line
        .and_then(|line| line.get(..pos.start.column.saturating_sub(1)))
        .is_some_and(|prefix| prefix.contains('>'))
    {
        return false;
    }
    let Some(first) = line.and_then(|line| line.get(pos.start.column.saturating_sub(1)..)) else {
        return false;
    };
    let Some(tag) = first
        .strip_prefix('>')
        .map(|rest| rest.trim_start_matches([' ', '\t']))
        .and_then(|rest| rest.strip_prefix("[!"))
        .and_then(|rest| rest.split_once(']'))
    else {
        return false;
    };
    let (kind, tail) = tag;
    let known = matches!(kind, "NOTE" | "TIP" | "IMPORTANT" | "WARNING" | "CAUTION");
    let plain_end = tail
        .trim_end_matches('\r')
        .chars()
        .all(|c| c == ' ' || c == '\t')
        && !tail.trim_end_matches('\r').ends_with("  ");
    let body = (pos.start.line..pos.end.line)
        .filter_map(|at| lines.get(at))
        .any(|line| {
            let line = line.trim_start_matches([' ', '\t']);
            let line = line
                .strip_prefix('>')
                .map_or(line, |rest| rest.strip_prefix([' ', '\t']).unwrap_or(rest));
            !line.trim().is_empty()
        });
    known && plain_end && body
}

/// Comrak can leave a thematic line as paragraph text after consuming an
/// immediately preceding reference definition. The line still obeys GFM's
/// thematic-break grammar, regardless of the definition that preceded it.
pub(super) fn orphan_thematic(node: comrak::nodes::Node<'_>, lines: &[&str]) -> bool {
    let data = node.data.borrow();
    let pos = data.sourcepos;
    let Some(line) = lines.get(pos.end.line.saturating_sub(1)) else {
        return false;
    };
    let line = super::indented_setext::quote_content(line).1;
    let is_only_text = node.first_child().is_some_and(|child| {
        child.next_sibling().is_none()
            && matches!(&child.data.borrow().value, comrak::nodes::NodeValue::Text(value) if value == line.trim())
    });
    if !is_only_text {
        return false;
    }
    let spaces = line.bytes().take_while(|&b| b == b' ').count();
    let content_column = node
        .ancestors()
        .find_map(|ancestor| {
            let data = ancestor.data.borrow();
            match &data.value {
                comrak::nodes::NodeValue::Item(item) => {
                    Some(data.sourcepos.start.column.saturating_sub(1) + item.padding)
                }
                _ => None,
            }
        })
        .unwrap_or_default();
    if spaces.saturating_sub(content_column) > 3 {
        return false;
    }
    let mut mark = None;
    let mut count = 0;
    for c in line[spaces..].chars() {
        if c == ' ' || c == '\t' {
            continue;
        }
        if !matches!(c, '-' | '*' | '_') {
            return false;
        }
        if mark.is_some_and(|m| m != c) {
            return false;
        }
        mark = Some(c);
        count += 1;
    }
    count >= 3
}

pub(in crate::api) fn node_id(node: comrak::nodes::Node<'_>) -> usize {
    std::ptr::from_ref(node) as usize
}

pub(super) fn paired_abbreviation_tags(
    nodes: &[comrak::nodes::Node<'_>],
    gfm: bool,
) -> std::collections::HashSet<usize> {
    use comrak::nodes::NodeValue;
    let mut paired = std::collections::HashSet::new();
    if !gfm {
        return paired;
    }
    let mut opens: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for &node in nodes {
        let value = node.data.borrow();
        let NodeValue::HtmlInline(text) = &value.value else {
            continue;
        };
        if !is_abbr_tag(text) {
            continue;
        }
        let Some(parent) = node.parent() else {
            continue;
        };
        let parent = node_id(parent);
        if is_abbr_close(text) {
            if let Some(open) = opens.get_mut(&parent).and_then(Vec::pop) {
                paired.insert(open);
                paired.insert(node_id(node));
            }
        } else if !text.trim_end().ends_with("/>") {
            opens.entry(parent).or_default().push(node_id(node));
        }
    }
    paired
}

pub(super) fn is_abbr_tag(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    is_abbr_close(text)
        || lower
            .strip_prefix("<abbr")
            .and_then(|tail| tail.chars().next())
            .is_some_and(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c' | '>' | '/'))
}

pub(super) fn is_abbr_close(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower
        .strip_prefix("</abbr")
        .and_then(|tail| tail.strip_suffix('>'))
        .is_some_and(|space| {
            space
                .bytes()
                .all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
        })
}
