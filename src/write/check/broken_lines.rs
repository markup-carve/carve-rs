//! C2-W-117, C2-W-124: a line of a line block that holds a line ending. It reads back as several lines, so it is compared
//! with all of them, and the lines behind it with their own.

use super::super::node::{N, children, is_break, line_inlines, span};
use super::super::state::Writer;
use super::{Check, compare_block, refs, with_lost_content, written_newlines};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::kind;
use serde_json::json;

/// Compares the lines `es` of `owner` where the parse `as_` holds more of them. False where the line endings in `es` do
/// not account for the count.
pub(super) fn compare<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    es: Arr<'t>,
    as_: Arr<'_>,
    owner: N<'t>,
) -> bool {
    if kind(owner) != NodeKind::LineBlock || as_.len() <= es.len() {
        return false;
    }
    let lines: Vec<_> = es.iter().map(|e| (e, written_line(w, c, e))).collect();
    let count: usize = lines.iter().map(|(_, line)| line.count).sum();
    if count != as_.len() {
        return false;
    }
    let mut at = 0;
    for (e, line) in lines {
        let read = as_.slice(at, at + line.count).unwrap_or_else(Arr::empty);
        at += line.count;
        if let Some(only) = read.single() {
            compare_block(w, c, e, only);
        } else {
            compare_joined(w, c, e, read);
            c.losses.extend(line.breaks.iter().map(|&n| (n, None)));
        }
    }
    true
}

/// How a line of the tree was written: the count of its source lines, and the breaks that end the inner ones.
struct WrittenLine<'t> {
    count: usize,
    breaks: Vec<N<'t>>,
}

fn written_line<'t>(w: &mut Writer<'t>, c: &Check<'t>, e: N<'t>) -> WrittenLine<'t> {
    let mut nodes = with_lost_content(w, &refs(line_inlines(children(e))));
    // A hard break at the end of a line is the backslash that ends it.
    if nodes.last().is_some_and(|n| kind(n) == NodeKind::HardBreak) {
        nodes.pop();
    }
    WrittenLine {
        count: 1 + nodes
            .iter()
            .map(|&n| written_newlines(w, c.flags, n))
            .sum::<usize>(),
        breaks: nodes.into_iter().filter(|n| is_break(Some(*n))).collect(),
    }
}

/// Compares `e` with the parsed lines `read` as one line with a break between them: a hard break that ends one, or a
/// soft break.
fn compare_joined<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, e: N<'t>, read: Arr<'_>) {
    let mut content = Vec::new();
    for (at, line) in read.iter().enumerate() {
        let broken = read
            .get(at.wrapping_sub(1))
            .and_then(|line| children(line).last());
        if at > 0 && broken.is_none_or(|last| kind(last) != NodeKind::HardBreak) {
            content.push(json!({"type": "soft_break"}));
        }
        content.extend(children(line).iter().map(V::to_value));
    }
    let ends = read.first().and_then(span).zip(read.last().and_then(span));
    let pos = ends.map(|((start, _), (_, end))| json!({"startOffset": start, "endOffset": end}));
    let line = json!({"type": "line", "children": content, "pos": pos});
    with_made_nodes(c, |c| {
        compare_block(w, c, e, V::Json(&line));
    });
}

/// Runs `compare` on nodes that are gone after it: what it learns of them must not meet a later node at their address.
fn with_made_nodes<'t>(c: &mut Check<'t>, compare: impl FnOnce(&mut Check<'t>)) {
    let nodes = std::mem::take(&mut c.node_structure);
    let lists = std::mem::take(&mut c.inline_structure);
    compare(c);
    c.node_structure = nodes;
    c.inline_structure = lists;
}

#[cfg(test)]
mod tests {
    use super::super::match_nodes::intact_inline_structure;
    use super::*;

    #[test]
    fn nothing_is_kept_of_nodes_made_for_a_comparison() {
        let strong = json!({"type": "strong", "children": [{"type": "text", "value": "b"}]});
        let made = json!([strong]);
        let nodes = [V::Json(&strong)];
        let mut check = Check::default();
        with_made_nodes(&mut check, |c| {
            let read = V::Json(&made).as_array().unwrap_or_else(Arr::empty);
            assert!(intact_inline_structure(c, nodes[0], &nodes, read));
            assert!(!c.node_structure.is_empty() && !c.inline_structure.is_empty());
        });
        assert!(check.node_structure.is_empty() && check.inline_structure.is_empty());
    }
}
