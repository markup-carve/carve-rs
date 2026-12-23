//! Writing a block quote, with `>` lines or as a fence.
use super::{
    BlockParts, N, NodeKind, Writer, attribute_line, caption, children, columns, comment, emit,
    fenced, has_caption, is_fenced, is_read_into, is_region_marker, kind, s, trailing_comments,
    write_blocks, write_caption,
};

/// C2-A-082: how many comments at the end of a fenced quote stand between its closer and its caption, because a
/// container above them would read them in (C2-B-138). Every other comment stands inside the fence.
fn comments_below_closer(w: &Writer<'_>, node: N<'_>) -> usize {
    if !has_caption(node) {
        return 0;
    }
    let kids = children(node);
    let late = trailing_comments(kids);
    let split = kids.len() - late;
    let (Some(before), Some(first)) = (
        split.checked_sub(1).and_then(|at| kids.get(at)),
        kids.get(split),
    ) else {
        return 0;
    };
    if !is_read_into(w, before, first) {
        return 0;
    }
    let lines = kids.from(split).iter().all(|n| {
        kind(n) == NodeKind::Comment && s(n, "form") == Some("line") && !is_region_marker(n)
    });
    if lines { late } else { 0 }
}

pub(super) fn block_quote<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str, flags: u32) {
    attribute_line(w, node, prefix, &BlockParts::default());
    let kids = children(node);
    if is_fenced(w, node) {
        let split = kids.len() - comments_below_closer(w, node);
        let inside = kids.slice(0, split).unwrap_or(kids);
        fenced(w, node, prefix, " >", false, &mut |w| {
            write_blocks(w, inside, prefix, flags, false);
        });
        for late in kids.from(split) {
            comment(w, late, prefix);
        }
        write_caption(w, caption(node), prefix, flags);
        return;
    }
    if kids.is_empty() {
        emit(w, prefix, ">");
        write_caption(w, caption(node), prefix, flags);
        return;
    }
    w.lead = Some(w.lead.take().unwrap_or_else(|| prefix.to_string()) + "> ");
    w.lead_skip = w
        .lead
        .as_ref()
        .map_or(0, |l| columns(l).saturating_sub(columns(prefix) + 2));
    write_blocks(w, kids, &format!("{prefix}> "), flags, false);
    if w.lead.is_some() {
        emit(w, prefix, "");
    }
    write_caption(w, caption(node), prefix, flags);
}
