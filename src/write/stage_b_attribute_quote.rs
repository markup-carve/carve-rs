//! C2-W-088: a quoted attribute shape in a text swallows the smart quote behind it until the text's own quote is
//! escaped, which no parse asks for.

use super::super::GroupReads;
use super::super::groups::settle_kept;
use super::super::node::{N, children, for_each_slot, id, kind, s, text};
use super::super::repair::SavedGroup;
use super::super::state::Writer;
use super::plain::{Outcome, read_back};
use crate::ast::NodeKind;
use crate::view::Arr;

/// Escapes that quote in place of the brace behind it where every loss is one of those texts, and keeps it where the
/// group reads back.
pub(in crate::write) fn restore_attribute_quotes<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reported: usize,
    reads: GroupReads<'_>,
) {
    let quoted = quoted_texts(group);
    let losses = w.sp.losses.get(reported..).unwrap_or_default().to_vec();
    let is_quoted = |lost| quoted.iter().any(|text| Some(id(*text)) == lost);
    if quoted.is_empty() || !losses.iter().all(|loss| is_quoted(loss.node)) {
        return;
    }
    let saved = SavedGroup::new(w, group);
    for node in quoted {
        let brace = text(node).len() - 1;
        if let Some(escapes) = w.sp.escapes.get_mut(&id(node)) {
            escapes.retain(|&at| at != brace);
        }
        w.add_escape(node, brace - 1);
    }
    if read_back(w, (doc, group, first), &mut reads.round()) == Outcome::Kept {
        settle_kept(w, group, (first, reported), reads);
        return;
    }
    saved.restore(w, reported, group);
    w.sp.losses.truncate(reported);
    w.sp.losses.extend(losses);
}

/// The paragraph texts that end in `{key="{` before a smart quote.
fn quoted_texts<'t>(group: Arr<'t>) -> Vec<N<'t>> {
    let mut found = Vec::new();
    let mut pending: Vec<_> = group.iter().collect();
    while let Some(block) = pending.pop() {
        if kind(block) != NodeKind::Paragraph {
            for_each_slot(block, false, &mut |slot, _, _| pending.extend(slot.iter()));
            continue;
        }
        let kids = children(block);
        let pairs = kids.iter().zip(kids.iter().skip(1));
        found.extend(
            pairs
                .filter(|(text, quote)| opens_quoted_value(*text) && is_double_quote(*quote))
                .map(|(text, _)| text),
        );
    }
    found
}

fn opens_quoted_value(node: N<'_>) -> bool {
    let Some(head) = text(node).strip_suffix("=\"{") else {
        return false;
    };
    kind(node) == NodeKind::Text
        && head
            .rfind(['{', '}', '\n'])
            .is_some_and(|at| head.as_bytes().get(at) == Some(&b'{'))
}

fn is_double_quote(node: N<'_>) -> bool {
    kind(node) == NodeKind::SmartPunctuation
        && s(node, "kind") == Some("left_double_quote")
        && s(node, "source") == Some("\"")
}
