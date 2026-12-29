//! The slot walks of the generated `Node` families.
use std::fmt::Write;

/// The slot walk of the owned family: each node-bearing slot as one list, a single node or JSON.
pub(super) fn emit_owned_slots(out: &mut String, lists: &str, walk: &str) {
    let _ = write!(
        out,
        "
/// Visits every node-bearing slot, a list, a single node or a JSON field holding nodes, mutable.
// generated from the schema
pub fn for_each_slot_mut(&mut self, f: &mut dyn FnMut(crate::ast::owned::SlotMut<'_>)) {{
    match self {{
{lists}            _ => {{}}
    }}
}}

/// [`Self::for_each_slot_mut`] with slots that a walk can keep in a list of its own.
pub(crate) fn lend_slots_mut<'s>(&'s mut self, f: &mut dyn FnMut(crate::ast::owned::SlotMut<'s>)) {{
    match self {{
{lists}            _ => {{}}
    }}
}}

/// [`Self::for_each_child`] with nodes that a walk can keep in a list of its own.
pub(crate) fn lend_children<'s>(&'s self, f: &mut dyn FnMut(&'s Node)) {{
    match self {{
{walk}            _ => {{}}
    }}
}}
"
    );
}

/// The accessors only the arena family has: setting and rebuilding slots in place.
pub(super) fn emit_arena_slots(
    out: &mut String,
    children_slot: &str,
    addr: &str,
    lists: &str,
    other_slots: &str,
) {
    let _ = write!(
        out,
        "
/// Whether a walk needs slots beyond children, apart from opaque metadata.
#[must_use]
pub(crate) fn has_other_slots(&self) -> bool {{
    match self {{
{other_slots}        _ => false,
    }}
}}

/// Sets the primary `children` slot; false when the type has none.
pub fn set_children(&mut self, kids: &'a mut [Node<'a>]) -> bool {{
    match self {{
{children_slot}            _ => return false,
    }}
    true
}}

/// The address of the node's own struct, which stays put when a list is rebuilt around it.
#[must_use]
pub fn payload_addr(&self) -> usize {{
    match self {{
{addr}        }}
}}

/// Visits every node-bearing slot, a list or a single node, mutable.
// generated from the schema
pub fn for_each_slot_mut<'s>(&'s mut self, f: &mut dyn FnMut(crate::ast::SlotMut<'s, 'a>)) {{
    match self {{
{lists}            _ => {{}}
    }}
}}
"
    );
}

/// Match the wire fields to the owned visitor without inspecting JSON shapes.
pub(super) fn emit_wire_slots(
    out: &mut String,
    groups: &std::collections::BTreeMap<String, Vec<String>>,
) {
    out.push_str(
        "
pub(crate) enum WireSlot {
    List(&'static str),
    One(&'static str),
    Named(&'static str),
}

pub(crate) fn wire_slots(kind: crate::api::NodeType) -> &'static [WireSlot] {
    match kind {
",
    );
    for (fields, variants) in groups {
        let _ = writeln!(out, "        {} => &[{fields}],", variants.join(" | "));
    }
    out.push_str(
        "        _ => &[],
    }
}
",
    );
}
