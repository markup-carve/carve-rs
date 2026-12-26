//! The core node that a source form of an extension reads back as, compared with the record it was written from.

use crate::ast::NodeKind;
use crate::view::V;
use crate::write::node::{
    caption, children, classes, has, kind, list, lists_equal, plain_text, s, same_type, trees_equal,
};
use crate::write::state::Writer;
use crate::write::unhosted_fields::holds_foreign_data;

/// Whether the inline extension `actual` has the name and the content of `core`.
pub(super) fn is_same_inline(core: V<'_>, actual: V<'_>) -> bool {
    kind(actual) == NodeKind::InlineExtension
        && s(core, "name") == s(actual, "name")
        && lists_equal(children(core), children(actual))
}

/// Whether the block `actual` has the form, the `name` and the content of `core`.
pub(super) fn is_same_block(core: V<'_>, actual: V<'_>, name: &str) -> bool {
    if !same_type(core, actual) {
        return false;
    }
    let is_named = match kind(actual) {
        NodeKind::CodeBlock => {
            return s(actual, "syntax") == Some(name)
                && s(actual, "value") == s(core, "value")
                && match (caption(core), caption(actual)) {
                    (None, None) => true,
                    (Some(expected), Some(found)) => trees_equal(expected, found),
                    _ => false,
                };
        }
        NodeKind::LeafExtension => s(actual, "name") == Some(name),
        NodeKind::Div => classes(actual).contains(&name),
        _ => false,
    };
    is_named && lists_equal(children(core), children(actual))
}

/// Whether the read `core` has the fields of `source`. A title or a label with a line feed ends the opener.
pub(super) fn holds_opener(core: V<'_>, source: V<'_>) -> bool {
    let same_label = s(core, "groupLabel") == s(source, "groupLabel");
    let body = s(source, "body").unwrap_or("");
    match kind(core) {
        NodeKind::Div => has(core, "title") == has(source, "title") && same_label,
        NodeKind::CodeBlock => {
            let title = list(core, "title").map(plain_text);
            s(core, "syntax") == s(source, "name")
                && s(core, "value") == Some(body)
                && title.as_deref() == s(source, "title")
                && same_label
        }
        _ => {
            s(source, "form") != Some("fence")
                && !has(source, "title")
                && !has(source, "groupLabel")
        }
    }
}

/// The common fields that an extension node has beside its attributes, in the order of a node.
pub(super) const HOST_FIELDS: [&str; 4] = ["lang", "dir", "metadata", "data"];

/// The [`HOST_FIELDS`] of `node`, as a core node has them.
pub(super) fn host_fields<'t>(
    w: &Writer<'_>,
    node: V<'t>,
) -> impl Iterator<Item = (&'static str, V<'t>)> {
    let data = holds_foreign_data(node, w.identity_v1);
    HOST_FIELDS
        .into_iter()
        .filter(move |field| *field != "data" || data)
        .filter_map(move |field| Some((field, node.get(field)?)))
}
