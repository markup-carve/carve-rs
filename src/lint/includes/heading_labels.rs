//! C2-N-054 and C2-I-084: only a non-shortcut link can fall back
//! to the expanded document's heading text after file lookup.

use super::{HashSet, V};
use crate::ast::Node;
use crate::resolve::{heading_key_plain, heading_label, walk::Slots};

#[derive(Default)]
pub(super) struct HeadingLabels(HashSet<String>);

impl HeadingLabels {
    pub(super) fn eligible(node: V<'_>) -> bool {
        matches!(node, V::Node(Node::Link(link))
            if link.namespace == Some("link")
            && link.ref_form != Some(crate::ast::LinkRefForm::Shortcut))
    }

    pub(super) fn of(tree: V<'_>) -> Self {
        let mut labels = Self::default();
        let V::Doc(doc) = tree else { return labels };
        let mut walk = Slots::new(doc.children, ());
        while let Some((node, ())) = walk.next() {
            walk.descend(node, ());
            if let Node::Heading(h) = node
                && (h.generated_id.is_some() || h.attrs.as_ref().is_some_and(|a| a.id.is_some()))
            {
                labels.0.insert(heading_label(h.children));
            }
        }
        labels
    }

    pub(super) fn contains(&self, key: &str) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let plain = heading_key_plain(key, &crate::Arena::new());
        !plain.is_empty() && self.0.contains(&plain)
    }
}
