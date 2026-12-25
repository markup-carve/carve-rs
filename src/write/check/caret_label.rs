//! C2-I-087, C2-I-089: which links and spans that start with a caret a pending text `^[` lets form.

use super::super::attrs::plain_block;
use super::super::node::{N, children, id, s, text, written_inlines};
use super::super::note_pairs::{leading_caret_text, unmarked_content};
use super::super::state::Writer;
use crate::ast::NodeKind;
use crate::chars::is_flank_space;
use crate::view::V;
use crate::write::grammar::{self, byte, ch};
use crate::write::node::kind;

/// Whether a pending note can let the link or span `pair`, whose text starts with a caret, form. The label behind `[^` runs
/// to the next `]`, so it can where the label is blank or where the content spells a `]` before its own closer.
pub fn forms_in_pending_note(w: &Writer<'_>, pair: N<'_>) -> bool {
    let first = leading_caret_text(pair).map(id);
    let mut label = Label {
        blank: true,
        depth: 0,
    };
    children(pair).iter().any(|node| label.ends(w, node, first)) || label.blank
}

struct Label {
    blank: bool,
    /// The text `[` before the cursor.
    depth: usize,
}

impl Label {
    /// Whether `node` ends the label early. `first`: the text that starts with the caret of the label.
    fn ends(&mut self, w: &Writer<'_>, node: N<'_>, first: Option<usize>) -> bool {
        if let Some(content) = unmarked_content(node) {
            return content.iter().any(|child| self.ends(w, child, first));
        }
        match kind(node) {
            NodeKind::Text => {
                let value = text(node);
                self.text_ends(match value.strip_prefix(ch::CARET) {
                    Some(rest) if first == Some(id(node)) => rest,
                    _ => value,
                })
            }
            NodeKind::SoftBreak => false,
            NodeKind::HardBreak => {
                // The backslash that a hard break is written with is content of the label.
                self.blank &= w.notes.bare_breaks.contains(&id(node));
                false
            }
            _ => {
                self.blank = false;
                atom_ends(node)
                    || written_inlines(node)
                        .into_iter()
                        .any(|child| self.ends(w, child, first))
            }
        }
    }

    /// A text `]` without its `[` takes a backslash, so it does not end the label.
    fn text_ends(&mut self, value: &str) -> bool {
        self.blank &= value.trim_matches([' ', '\t', '\n']).is_empty();
        quotes_closer(value)
            || value.bytes().any(|b| {
                self.depth += usize::from(b == byte::LBRACKET);
                b == byte::RBRACKET && self.depth > 0
            })
    }
}

/// Whether `node` or a node below it is link or span text starting with a caret that a pending text `^[` lets form
/// (C2-W-125 case eight). `every`: a footnote key label counts too, for siblings with a literal brace.
pub(super) fn holds_caret_pair(w: &Writer<'_>, node: V<'_>, every: bool) -> bool {
    let kids = children(node);
    let leading = matches!(kind(node), NodeKind::Link | NodeKind::Span)
        && leading_caret_text(node).is_some()
        && (every || forms_in_pending_note(w, node));
    leading
        || (kind(node) != NodeKind::InlineFootnote
            && kids.iter().any(|k| holds_caret_pair(w, k, every)))
}

/// C2-I-033: whether an intact attribute block of `value` quotes a `]`, which takes no backslash.
fn quotes_closer(value: &str) -> bool {
    if !value.contains(ch::RBRACKET) {
        return false;
    }
    let mut blocks = crate::attr::BlockMemo::default();
    let mut at = 0;
    while let Some(found) = value.get(at..).and_then(|rest| rest.find(ch::LBRACE)) {
        let start = at + found;
        at = start + 1;
        if let Some((_, end)) = blocks.parse(value, start) {
            if value
                .get(start..end)
                .is_some_and(|block| block.contains(ch::RBRACKET))
            {
                return true;
            }
            at = end;
        }
    }
    false
}

/// Whether the spelling of an inline node ends a label: a label reads no atom (C2-I-076).
fn atom_ends(node: N<'_>) -> bool {
    match kind(node) {
        kind if grammar::bracket_construct(kind) => true,
        NodeKind::CitationGroup => true,
        // C2-W-059: a braced comment is written with a space before its value.
        NodeKind::Comment => {
            s(node, "form") != Some("braced") || spells_end(&format!(" {}", text(node)))
        }
        _ => spells_end(&plain_block(node)) || field_ends(node),
    }
}

/// Whether a field that a node spells ends a label. The content is read as nodes, and the rest is not written.
fn field_ends(value: V<'_>) -> bool {
    const NOT_SPELLED: [&str; 13] = [
        "type",
        "children",
        "pairs",
        "attrs",
        "id",
        "data",
        "pos",
        "segments",
        "metadata",
        "dir",
        "lang",
        "origin",
        "expansion",
    ];
    if let Some(value) = value.as_str() {
        return spells_end(value);
    }
    if let Some(items) = value.as_array() {
        return items.into_iter().any(field_ends);
    }
    let mut ends = false;
    value.each(&mut |name, field| ends |= !NOT_SPELLED.contains(&name) && field_ends(field));
    ends
}

/// Whether `spelling` holds a bare `]`, or the start of a line comment, which leaves the label without a closer
/// (C2-I-077).
fn spells_end(spelling: &str) -> bool {
    let mut before = None;
    let mut chars = spelling.char_indices();
    while let Some((at, ch)) = chars.next() {
        match ch {
            '\\' => {
                before = chars.next().map(|(_, escaped)| escaped);
            }
            ch::RBRACKET => return true,
            '%' if before.is_some_and(is_flank_space)
                && spelling
                    .get(at..)
                    .is_some_and(|rest| rest.starts_with(grammar::LINE_COMMENT)) =>
            {
                return true;
            }
            _ => before = Some(ch),
        }
    }
    false
}
