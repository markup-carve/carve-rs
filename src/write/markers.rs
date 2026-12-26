//! C2-W-011: a definition term, a definition description and a caption have no attribute line of their own
//! (carve-js `markerFieldLosses`). A term's line is read as attributes of its list, so the loss belongs to the term.
use super::node::{caption, children, for_each_slot, has, id, is_inline_parent, ty};
use super::state::{Loss, Writer};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::V;
use crate::write::node::kind;

const FIELDS: [&str; 3] = ["attrs", "lang", "dir"];

/// Moves a list's `attrs` loss to its terms and reports every field of a marker-owned node that was written.
pub(super) fn report(w: &mut Writer<'_>, doc: V<'_>) {
    let (markers, moved_lists) = find(doc);
    if !moved_lists.is_empty() {
        w.sp.losses.retain(|loss| {
            !(loss.code == "field-unspellable"
                && loss.node.is_some_and(|n| moved_lists.contains(&n))
                && loss.message.contains("field attrs of a definition_list"))
        });
    }
    for node in markers {
        for field in FIELDS.into_iter().filter(|f| has(node, f)) {
            lose_field(w, node, field);
        }
    }
}

/// The marker-owned nodes that are written, and the lists without attributes whose terms have them.
fn find(doc: V<'_>) -> (Vec<V<'_>>, AddrSet<usize>) {
    let mut markers = Vec::new();
    let mut moved_lists = AddrSet::default();
    let mut pending = vec![doc];
    while let Some(node) = pending.pop() {
        match kind(node) {
            // The children of an expanded include are not written; its caption is.
            NodeKind::Include => {
                pending.extend(caption(node));
                continue;
            }
            NodeKind::DefinitionList if !has(node, "attrs") && has_term_attrs(node) => {
                moved_lists.insert(id(node));
            }
            k if is_marker(k) => markers.push(node),
            _ => {}
        }
        // Markers are blocks: inline content holds none, only a caption beside it can.
        if is_inline_parent(node) {
            pending.extend(caption(node));
            continue;
        }
        for_each_slot(node, false, &mut |nodes, _, _| pending.extend(nodes.iter()));
    }
    (markers, moved_lists)
}

/// A node type without an attribute line of its own.
pub(super) const fn is_marker(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::DefinitionTerm | NodeKind::DefinitionDescription | NodeKind::Caption
    )
}

fn has_term_attrs(list: V<'_>) -> bool {
    children(list)
        .iter()
        .any(|c| kind(c) == NodeKind::DefinitionTerm && has(c, "attrs"))
}

fn lose_field(w: &mut Writer<'_>, node: V<'_>, field: &str) {
    let step = format!("/{field}");
    let reported = w.sp.losses.iter().any(|loss| {
        loss.code == "field-unspellable"
            && loss.node == Some(id(node))
            && loss.step.as_deref() == Some(step.as_str())
    });
    if !reported {
        w.sp.losses.push(Loss {
            code: "field-unspellable",
            message: format!(
                "Carve source cannot spell field {field} of a {} node here",
                ty(node)
            ),
            node: Some(id(node)),
            step: Some(step),
            at: None,
            holds_fallback: false,
        });
    }
}
