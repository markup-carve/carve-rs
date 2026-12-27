//! C2-L-036: a pipe table needs a row, so a table without one is delimited, also where that form loses some of it.

use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{children, has, id, kind};
use crate::write::state::{Writer, lose};

pub(super) fn is_rowless(table: V<'_>) -> bool {
    let mut entries = children(table).iter().flat_map(children);
    !entries.any(|entry| kind(entry) == NodeKind::TableRow)
}

/// C2-W-117: the head, the foot, the comments and the attributes of a body, which this form cannot hold.
pub(super) fn lose_empty_groups(w: &mut Writer<'_>, table: V<'_>) {
    for group in children(table) {
        if kind(group) != NodeKind::TableBody {
            // The loss of a comment in it does not explain this one.
            w.read_forms.unread.insert(id(group));
            lose(w, group, None);
        } else if has(group, "attrs") {
            lose(w, group, Some("attrs"));
        }
        for comment in children(group) {
            lose(w, comment, None);
        }
    }
}
