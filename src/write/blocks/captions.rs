//! Writing a caption's single paragraph under its block.
use super::{
    N, NodeKind, Writer, children, emit_lines, escape_backtick_kind, grammar, has, id, kind, lose,
    refs, write_content,
};

/// C2-W-053: `^`, one space and the content, directly below the block.
pub(super) fn write_caption<'t>(w: &mut Writer<'t>, node: Option<N<'t>>, prefix: &str, flags: u32) {
    let Some(node) = node else { return };
    let blocks = children(node);
    let Some(block) = blocks.first() else {
        lose(w, node, None);
        return;
    };
    if has(node, "short") {
        lose(w, node, Some("short"));
    }
    let mut nodes = refs(children(block));
    // C2-B-146, C2-W-117: only leading soft breaks cannot occupy the caret line.
    let first = nodes
        .iter()
        .take_while(|n| kind(**n) == NodeKind::SoftBreak)
        .count();
    for &lost in nodes.get(..first).unwrap_or(&[]) {
        lose(w, lost, None);
    }
    if first == nodes.len() {
        lose(w, node, None);
        return;
    }
    nodes.drain(..first);
    escape_backtick_kind(w, &nodes);
    let text = w
        .authored_leaves
        .contents
        .get(&id(block))
        .cloned()
        .unwrap_or_else(|| write_content(w, &nodes, flags));
    if text
        .strip_suffix('\r')
        .is_some_and(crate::chars::is_blank_line)
    {
        lose(w, node, None);
        return;
    }
    if let Some(part) = w.caption_parts.get_mut(&id(block)) {
        part.text.clone_from(&text);
    }
    w.lead = Some(w.lead.take().unwrap_or_else(|| prefix.to_string()) + grammar::CAPTION_START);
    emit_lines(w, prefix, "  ", &text);
}
