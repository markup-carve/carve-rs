//! C2-L-036: a pipe table needs a row, so a table without one is delimited, also where that form loses some of it.

use super::columns;
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use crate::write::node::{children, descendants, has, id, kind};
use crate::write::state::{Writer, lose};

pub(super) fn is_rowless(table: V<'_>) -> bool {
    let mut entries = children(table).iter().flat_map(children);
    !entries.any(|entry| kind(entry) == NodeKind::TableRow)
}

/// Whether an entry of `owner` is written: a table without rows is written with its bodies only, and
/// [`lose_empty_groups`] reports its other entries.
pub(in crate::write) fn written_entries(owner: V<'_>) -> impl Fn(V<'_>) -> bool + use<> {
    let holds_bodies_only = kind(owner) == NodeKind::Table && is_rowless(owner);
    move |entry| !holds_bodies_only || kind(entry) == NodeKind::TableBody
}

/// C2-W-117: the head, the foot and the comments, which this form cannot hold.
pub(super) fn lose_empty_groups(w: &mut Writer<'_>, table: V<'_>) {
    w.sources.rowless_tables.insert(id(table));
    for group in children(table) {
        if kind(group) != NodeKind::TableBody {
            // The loss of a comment in it does not explain this one.
            w.read_forms.unread.insert(id(group));
            lose(w, group, None);
        }
        for comment in children(group) {
            lose(w, comment, None);
        }
    }
}

/// C2-W-117: the columns and the fields of a body that this form cannot hold, for each such table of `group` where the
/// comparison ended in front of it. Reported behind `reported`, after the comparison, whose escapes depend on the losses.
pub(in crate::write) fn report_rowless_tables(w: &mut Writer<'_>, group: Arr<'_>, reported: usize) {
    let losses = w.sp.losses.get(reported..).unwrap_or_default();
    // C2-W-133: nothing is checked where a parse was refused.
    if w.sources.rowless_tables.is_empty()
        || losses.iter().any(|loss| loss.code == "writer-refused")
    {
        return;
    }
    let mut nodes: Vec<_> = group.iter().collect();
    group.iter().for_each(|node| descendants(node, &mut nodes));
    nodes.retain(|node| w.sources.rowless_tables.contains(&id(*node)));
    for table in nodes {
        if !columns(table).is_empty() {
            lose(w, table, Some("columns"));
        }
        for body in children(table) {
            for field in ["attrs", "dir", "lang"] {
                if kind(body) == NodeKind::TableBody && has(body, field) {
                    lose(w, body, Some(field));
                }
            }
        }
    }
}
