use super::{
    AltForm, IN_CELL, IN_NOTE, V, Writer, alt_source, children, collapsed_alt, escape_pipes, has,
    id, lose_broken_title, raw_reference, s, target,
};
use crate::ast::NodeKind;
use crate::block::{
    line::Cursor,
    shapes::{table_row_shape, thematic_break},
};
use crate::write::check::Chunk;
use crate::write::grammar::{self, ch};
use crate::write::node::kind;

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
    let alt = image_alt(w, node, flags & IN_NOTE != 0);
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

/// An image whose alt text did not take the form that C2-W-097 names.
#[derive(Clone, Copy)]
pub(in crate::write) struct OtherAlt {
    pub image: usize,
    /// An earlier form to try where the image stands.
    pub form: AltForm,
    /// Whether the image stands in an inline footnote.
    pub noted: bool,
}

/// C2-W-089, C2-W-097: the alt text of an image. The clause's bracket count cannot see every atom (a reference label
/// after `[^` is taken whole, C2-I-076), so where its spelling does not read back as the image with its alt, the first
/// of the bare, unswapped and every-bracket forms that does is taken. Behind an open `^[` an earlier form can read back
/// (C2-I-089), which `StageB::place_alts` tests.
fn image_alt(w: &mut Writer<'_>, node: V<'_>, noted: bool) -> String {
    const OTHER_FORMS: [AltForm; 3] = [AltForm::Bare, AltForm::Unswapped, AltForm::Every];
    let alt = s(node, "alt").unwrap_or("");
    // C2-W-075: a collapsed or shortcut alt is checked against its key by `collapsed_alt`.
    let keyed = grammar::content_label(node);
    if let Some(form) = w.notes.placed_alts.get(&id(node)) {
        return alt_source(alt, *form, true);
    }
    // The folded alt itself is the key for these forms; an added escape changes lookup.
    let spelled = alt_source(alt, AltForm::Clause, !keyed);
    if keyed || !may_misread(alt) {
        return spelled;
    }
    let tail = if has(node, "key") { "[k]" } else { "()" };
    if reads_back_alt(w, &spelled, alt, tail, false) {
        return spelled;
    }
    let mut earlier = vec![(AltForm::Clause, spelled)];
    for form in OTHER_FORMS {
        let candidate = alt_source(alt, form, true);
        if earlier.iter().any(|(_, other)| *other == candidate) {
            continue;
        }
        if reads_back_alt(w, &candidate, alt, tail, false) {
            // The content of an inline footnote reads the same wherever the footnote stands, so one read there finds
            // the form. Behind a text `^[` only the whole group can tell.
            let place = earlier
                .iter()
                .find(|(_, other)| !noted || reads_back_alt(w, other, alt, tail, true));
            if let Some(&(form, _)) = place {
                w.notes.other_alts.push(OtherAlt {
                    image: id(node),
                    form,
                    noted,
                });
            }
            return candidate;
        }
        earlier.push((form, candidate));
    }
    earlier.swap_remove(0).1
}

/// Whether `alt` holds a bracket beside a form that changes how brackets pair: a caret (C2-I-087, C2-I-089), a tail or
/// label glued to a closing bracket (C2-I-066, C2-I-072), or the opener of an atom (C2-I-005).
fn may_misread(alt: &str) -> bool {
    alt.contains([ch::LBRACKET, ch::RBRACKET])
        && (grammar::ALT_OPENERS.find(alt.as_bytes()).is_some()
            || alt.contains(grammar::ADJACENT_BRACKETS))
}

/// Whether `![spelled]` with `tail` reads as one image whose alt is `alt` (C2-I-074), on its own or, where `noted`, as
/// the content of an inline footnote.
fn reads_back_alt(w: &mut Writer<'_>, spelled: &str, alt: &str, tail: &str, noted: bool) -> bool {
    let keys = std::iter::once("k".to_string()).collect();
    let image = format!("![{spelled}]{tail}");
    let chunk = Chunk::new(if noted {
        format!("{}{image}]\n", grammar::INLINE_NOTE)
    } else {
        format!("{image}\n")
    });
    let mut read = children(chunk.parse_keys(w, Some(&keys)))
        .single()
        .and_then(|p| children(p).single());
    if noted {
        read = read
            .filter(|note| kind(*note) == NodeKind::InlineFootnote)
            .and_then(|note| children(note).single());
    }
    read.is_some_and(|img| kind(img) == NodeKind::Image && s(img, "alt") == Some(alt))
}
