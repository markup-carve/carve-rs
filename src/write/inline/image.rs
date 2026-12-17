use super::{
    IN_CELL, V, Writer, collapsed_alt, escape_pipes, has, id, image_alt, lose_broken_title,
    raw_reference, s, target,
};
use crate::block::{
    line::Cursor,
    shapes::{table_row_shape, thematic_break},
};

pub(super) fn image_node(w: &mut Writer<'_>, node: V<'_>, flags: u32) -> String {
    if !has(node, "alt") && !crate::write::node::flag(node, "decorative") {
        w.unknown_alts.insert(id(node));
    }
    if !has(node, "src") && !has(node, "key") {
        w.unknown_srcs.insert(id(node));
    }
    if let Some(raw) = raw_reference(w, node, flags) {
        w.raw_refs.push(raw.clone());
        return format!("!{raw}");
    }
    let pipes = flags & IN_CELL != 0;
    lose_broken_title(w, node);
    let alt = image_alt(w, node);
    let alt = collapsed_alt(w, node, alt);
    let alt = if pipes {
        escape_pipes(&alt)
    } else {
        protect_lines(alt)
    };
    format!(
        "![{alt}]{}",
        target(node, s(node, "src").unwrap_or(""), flags)
    )
}

/// C2-W-097: only interior lines stand alone between the image brackets.
/// A table cell joins lines and escapes its own pipes instead.
fn protect_lines(alt: String) -> String {
    let Some((first, rest)) = alt.split_once('\n') else {
        return alt;
    };
    let mut out = String::with_capacity(alt.len());
    out.push_str(first);
    out.push('\n');
    let mut tail = rest;
    while let Some((line, next)) = tail.split_once('\n') {
        let cursor = Cursor::new(line, 0);
        if thematic_break(&cursor) || table_row_shape(&cursor).is_some() {
            out.push('\\');
        }
        out.push_str(line);
        out.push('\n');
        tail = next;
    }
    out.push_str(tail);
    out
}
