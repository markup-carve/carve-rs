//! C2-W-088: a quoted attribute shape in a text swallows the smart quote behind it until the text's own quote is
//! escaped, which no parse asks for.

use super::super::compare::reads_as;
use super::super::groups::settle_kept;
use super::super::node::{N, for_each_slot, id, kind, s, text};
use super::super::repair::SavedGroup;
use super::super::state::{Loss, Writer};
use super::super::{GroupReads, group_source};
use super::fits_budget;
use super::plain::{Outcome, read_back};
use crate::ast::NodeKind;
use crate::view::Arr;

/// Escapes that quote in place of the brace behind it, and keeps it where the group reads back.
pub(in crate::write) fn restore_attribute_quotes<'t>(
    w: &mut Writer<'t>,
    (doc, group, first): (N<'t>, Arr<'t>, bool),
    reported: usize,
    reads: GroupReads<'_>,
) {
    let quoted = quoted_texts(group);
    let losses = w.sp.losses.get(reported..).unwrap_or_default().to_vec();
    if quoted.is_empty() || losses.iter().any(|loss| loss.code == "writer-refused") {
        return;
    }
    // C2-W-124: a lost attribute can hide the lost quote it belongs to, so the parse decides.
    let attributes: Vec<_> = (losses.iter())
        .filter(|loss| is_atom_attribute(w, loss))
        .cloned()
        .collect();
    if attributes.len() == losses.len() {
        if !fits_budget(w, first) {
            return;
        }
        let source = group_source(w, first);
        if reads.read(w, source, |w, parsed| reads_as(w, group, parsed)) {
            return;
        }
    }
    let saved = SavedGroup::new(w, group);
    // The new spelling reports what it leaves out itself.
    for loss in &losses {
        if let Some(node) = loss.node
            && !is_atom_attribute(w, loss)
        {
            w.sp.lost.remove_place(node, loss.place());
        }
    }
    for node in quoted {
        let brace = text(node).len() - 1;
        if let Some(escapes) = w.sp.escapes.get_mut(&id(node)) {
            escapes.retain(|&at| at != brace);
        }
        w.add_escape(node, brace - 1);
    }
    let mut round = reads.round();
    let kept = match read_back(w, (doc, group, first), &mut round) {
        Outcome::Kept => true,
        Outcome::Refused => false,
        Outcome::Failed => {
            !attributes.is_empty() && (round.last).is_some_and(|parsed| reads_as(w, group, parsed))
        }
    };
    if kept {
        settle_kept(w, group, (first, reported), reads);
        return;
    }
    saved.restore(w, reported, group);
    w.sp.losses.truncate(reported);
    w.sp.losses.extend(losses);
}

/// C2-I-036: whether `loss` is that of an attribute on a node that hosts none, which no spelling keeps.
fn is_atom_attribute(w: &Writer<'_>, loss: &Loss) -> bool {
    let is_field = matches!(loss.step.as_deref(), Some("/attrs" | "/lang" | "/dir"));
    is_field
        && loss
            .node
            .is_some_and(|node| w.atom_attr_nodes.contains(&node))
}

/// The texts that end in `{key="{` before a smart quote.
fn quoted_texts(group: Arr<'_>) -> Vec<N<'_>> {
    let mut found = Vec::new();
    let mut pending = vec![group];
    while let Some(slot) = pending.pop() {
        let followed = slot.iter().zip(slot.iter().skip(1));
        found.extend(
            followed
                .filter(|(text, quote)| opens_quoted_value(*text) && is_double_quote(*quote))
                .map(|(text, _)| text),
        );
        for node in slot {
            for_each_slot(node, false, &mut |slot, _, _| pending.push(slot));
        }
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
