//! The two forms of a div with the class `hardbreaks`: its opener and the class form (C2-W-081).

use super::blocks::div_name;
use super::node::{classes, for_each_slot, has, id, kind};
use super::state::Writer;
use crate::ast::NodeKind;
use crate::view::V;

pub const HARD_BREAKS_CLASS: &str = "hardbreaks";

/// C2-W-081: the opener of a hard-break block stands for the class, which it adds last. It makes every line end a hard
/// break, so a div with a soft break has the class form. It has no place for a name, so without a fact a div that has
/// one keeps it on its opener.
pub(super) fn uses_hard_break_opener(w: &Writer<'_>, node: V<'_>) -> bool {
    let classes = classes(node);
    if classes.last() != Some(&HARD_BREAKS_CLASS) || has(node, "title") || has(node, "groupLabel") {
        return false;
    }
    w.fact(node)
        .and_then(|f| f.hard_break_opener)
        .unwrap_or_else(|| {
            (classes.len() == 1 || div_name(w, node).is_none()) && !holds_soft_break(w, node)
        })
}

/// Whether the content of the hard-break div `div` holds a soft break. Each div is read once, so a nest stays linear.
fn holds_soft_break(w: &Writer<'_>, div: V<'_>) -> bool {
    if let Some(&known) = w.below.soft_break_divs.borrow().get(&id(div)) {
        return known;
    }
    let mut found = false;
    let mut pending = vec![div];
    while let Some(node) = pending.pop() {
        for_each_slot(node, false, &mut |nodes, slot, _| {
            if slot.starts_with("title") || !super::hidden_losses::is_written_slot(node, slot) {
                return;
            }
            for child in nodes {
                if kind(child) == NodeKind::SoftBreak
                    || (is_hard_break_div(child) && holds_soft_break(w, child))
                {
                    found = true;
                } else if !is_hard_break_div(child) {
                    pending.push(child);
                }
            }
        });
        if found {
            break;
        }
    }
    w.below.soft_break_divs.borrow_mut().insert(id(div), found);
    found
}

fn is_hard_break_div(node: V<'_>) -> bool {
    kind(node) == NodeKind::Div && classes(node).contains(&HARD_BREAKS_CLASS)
}
