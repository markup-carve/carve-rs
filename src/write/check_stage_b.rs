//! Ordered, parse-free repairs for a missing Stage B inline node (C2-W-125).

use super::{
    Check, N, Writer, change_form, children, closing_mark, escape_after, escape_at,
    escape_attribute_key, escape_before, escape_before_extension, escape_closer_before_brace,
    escape_in_content, escape_key_caret, escape_lone_bracket, escape_owner_mark, escape_text_note,
    has_other_form, id, is_escaped, last_text, lost_or_split, reads_on, s, scan_lone_brackets,
    text, text_at, ty, write_inlines, written_texts_below,
};
use crate::view::V;

pub(super) fn repair<'t>(
    w: &mut Writer<'t>,
    check: &mut Check<'t>,
    nodes: &[N<'t>],
    index: usize,
) -> bool {
    let Some(node) = nodes.get(index).copied() else {
        return false;
    };
    let alternate = matches!(ty(node), "emphasis" | "strong") && has_other_form(w, check, node);
    if lost_or_split(w, node) || !check.respelled.insert(id(node)) {
        return false;
    }
    let mut repair = Repair {
        w,
        check,
        nodes,
        index,
        node,
        alternate,
    };
    if repair.brace_before_node()
        || repair.smart_quote_right_neighbor()
        || repair.sigil_before_note()
        || repair.dash_before_hyphen()
        || repair.closer_or_bracket()
        || repair.text_lengthens_node()
        || repair.early_note_closer()
        || repair.attribute_key()
    {
        return true;
    }
    repair.alternate_form()
}

struct Repair<'a, 't> {
    w: &'a mut Writer<'t>,
    check: &'a mut Check<'t>,
    nodes: &'a [N<'t>],
    index: usize,
    node: N<'t>,
    alternate: bool,
}

impl<'t> Repair<'_, 't> {
    fn brace_before_node(&mut self) -> bool {
        // A glued literal brace can consume the next opener as a braced pair.
        let before = self
            .index
            .checked_sub(1)
            .and_then(|at| self.nodes.get(at))
            .and_then(|node| last_text(Some(*node)));
        let after = text_at(self.nodes, self.index + 1);
        let reads_past =
            after.is_some_and(|next| !text(next).starts_with('}') && reads_on(self.node, next));
        if !reads_past && let Some(before) = before {
            let value = text(before);
            if value.ends_with('{')
                && (self.check.inline_context.parsed_text_only || value.ends_with("{{"))
                && escape_at(self.w, self.check, before, value.len() - 1)
            {
                return true;
            }
        }
        self.brace_before_own_attribute()
            || self.brace_at_content_tail()
            || self.nested_opening_brace()
            || (self.check.inline_context.parsed_text_only && self.opening_brace(self.node))
            || (closing_mark(ty(self.node)).is_some_and(|mark| {
                children(self.node).first().is_some_and(|first| {
                    ty(first) == "text" && text(first).as_bytes().first() == Some(&mark)
                })
            }) && self.opening_brace(self.node))
    }

    fn brace_before_own_attribute(&mut self) -> bool {
        let Some(first) = children(self.node)
            .first()
            .filter(|first| ty(*first) == "text")
        else {
            return false;
        };
        let value = text(first).as_bytes();
        let equals = value.iter().position(|byte| !crate::attr::name_char(*byte));
        let Some(equals) = equals else { return false };
        if value.get(equals..equals + 2) != Some(b"={") {
            return false;
        }
        let written = write_inlines(
            self.w,
            self.nodes.get(self.index..).unwrap_or_default(),
            self.check.flags,
        );
        written.starts_with('{')
            && crate::attr::parse_block(&written, 0).is_some()
            && escape_at(self.w, self.check, first, equals + 1)
    }

    fn brace_at_content_tail(&mut self) -> bool {
        let Some(next) = text_at(self.nodes, self.index + 1) else {
            return false;
        };
        let Some(last) = last_text(Some(self.node)) else {
            return false;
        };
        if closing_mark(ty(self.node)).is_none() || !text(next).starts_with('}') {
            return false;
        }
        let value = text(last);
        value.rfind('{').is_some_and(|brace| {
            value
                .get(brace + 1..)
                .is_some_and(|tail| tail.contains('='))
                && escape_at(self.w, self.check, last, brace)
        })
    }

    fn nested_opening_brace(&mut self) -> bool {
        let mut pending = vec![self.node];
        while let Some(node) = pending.pop() {
            if closing_mark(ty(node)).is_some() && self.opening_brace(node) {
                return true;
            }
            pending.extend(children(node).iter());
        }
        false
    }

    fn opening_brace(&mut self, node: N<'t>) -> bool {
        let Some(last) = last_text(Some(node)) else {
            return false;
        };
        let value = text(last).as_bytes();
        let closer = closing_mark(ty(node));
        for at in (0..value.len()).rev() {
            if value.get(at) != Some(&b'{') {
                continue;
            }
            let next = value.get(at + 1).copied().or(closer);
            let closes = match (value.get(at + 1).copied(), next) {
                (Some(mark), _) => value
                    .get(at + 2..)
                    .is_some_and(|tail| tail.windows(2).any(|pair| pair == [mark, b'}'])),
                (None, Some(_)) => true,
                _ => false,
            };
            if closes
                && next.is_some_and(|byte| b"*/_~=^,+-".contains(&byte))
                && escape_at(self.w, self.check, last, at)
            {
                return true;
            }
        }
        false
    }

    fn smart_quote_right_neighbor(&mut self) -> bool {
        ty(self.node) == "smart_punctuation"
            && matches!(
                s(self.node, "kind"),
                Some("right_single_quote" | "right_double_quote")
            )
            && escape_after(self.w, self.check, self.nodes, self.index)
    }

    fn sigil_before_note(&mut self) -> bool {
        ty(self.node) == "inline_footnote"
            && escape_before(self.w, self.check, self.nodes, self.index)
    }

    fn dash_before_hyphen(&mut self) -> bool {
        ty(self.node) == "smart_punctuation"
            && s(self.node, "source")
                .is_some_and(|source| !source.is_empty() && source.bytes().all(|byte| byte == b'-'))
            && text_at(self.nodes, self.index + 1).is_some_and(|next| text(next).starts_with('-'))
            && escape_after(self.w, self.check, self.nodes, self.index)
    }

    fn closer_or_bracket(&mut self) -> bool {
        escape_before_extension(self.w, self.check, self.nodes, self.index)
            || escape_closer_before_brace(self.w, self.check, self.nodes, self.index)
            || self.unclosed_brackets()
            || escape_owner_mark(self.w, self.check, self.node)
            || escape_in_content(self.w, self.check, self.node)
            || escape_lone_bracket(self.w, self.check, self.node)
            || escape_key_caret(self.w, self.check, self.node)
    }

    fn unclosed_brackets(&mut self) -> bool {
        if !matches!(
            ty(self.node),
            "link" | "span" | "inline_footnote" | "inline_extension"
        ) {
            return false;
        }
        let mut asked = false;
        for (node, at, _) in scan_lone_brackets(self.w, self.check, self.node) {
            if text(node).as_bytes().get(at) == Some(&b'[')
                && escape_at(self.w, self.check, node, at)
            {
                self.check.closers.insert((id(node), at));
                asked = true;
            }
        }
        self.check.cut |= asked;
        asked
    }

    fn text_lengthens_node(&mut self) -> bool {
        matches!(
            ty(self.node),
            "code"
                | "literal_inline"
                | "math"
                | "raw_inline"
                | "mention"
                | "tag"
                | "link"
                | "image"
                | "autolink"
                | "inline_footnote"
        ) && escape_after(self.w, self.check, self.nodes, self.index)
    }

    fn early_note_closer(&mut self) -> bool {
        escape_text_note(
            self.w,
            self.check,
            self.nodes.get(..self.index).unwrap_or_default(),
        )
    }

    fn attribute_key(&mut self) -> bool {
        escape_attribute_key(
            self.w,
            self.check,
            self.nodes.get(self.index..).unwrap_or_default(),
        )
    }

    fn alternate_form(&mut self) -> bool {
        if !self.alternate || !self.check.constructs.is_empty() {
            return false;
        }
        change_form(self.check, self.node);
        true
    }
}

/// Whether a bare backtick in the content of the bracketed `es[i]` can pair with one in the text behind it.
pub(super) fn code_across_closer<'t>(
    w: &Writer<'t>,
    c: &Check<'t>,
    es: &[N<'t>],
    i: usize,
) -> bool {
    let bare_tick = |t: N<'t>| {
        text(t)
            .bytes()
            .enumerate()
            .any(|(at, b)| b == b'`' && !is_escaped(w, c, t, at))
    };
    es.get(i).is_some_and(|&e| {
        closing_mark(ty(e)) == Some(b']') && written_texts_below(e).into_iter().any(bare_tick)
    }) && text_at(es, i + 1).is_some_and(bare_tick)
}

/// The bracket constructs below `node` (C2-W-088).
pub(super) fn bracket_constructs(node: V<'_>) -> usize {
    children(node)
        .iter()
        .map(|child| {
            let own = matches!(
                ty(child),
                "footnote_ref" | "inline_footnote" | "link" | "span" | "image" | "inline_extension"
            );
            usize::from(own) + bracket_constructs(child)
        })
        .sum()
}
