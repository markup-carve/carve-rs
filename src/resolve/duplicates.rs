//! C2-A-039: authored ids that an earlier node in document order has.

use super::{Duplicate, slug, view, walk::every_node};
use crate::ast::{Document, Node};

/// C2-A-039: the later occurrences of each authored id in the view resolution visits.
pub(crate) fn duplicates_of(doc: &Document<'_>) -> Vec<Duplicate> {
    let _view = view::scope();
    let mut all = Vec::new();
    every_node(doc.children, &mut all, 1);
    let mut dups = Vec::new();
    reserve_authored(&all, &mut slug::Taken::default(), &mut dups);
    dups
}

/// Reserves the authored ids of `all`, in document order.
pub(super) fn reserve_authored(all: &[&Node<'_>], taken: &mut slug::Taken, dups: &mut Vec<Duplicate>) {
    // C2-N-072: an include's own id is no anchor and is not reserved.
    for n in all.iter().filter(|n| !matches!(n, Node::Include(_))) {
        if let Some(id) = n.attrs().and_then(|a| a.id)
            && !taken.reserve(id)
        {
            // C2-A-039, C2-N-058: the later occurrence is the duplicate.
            let at = n.pos().map_or(0, |p| std::ptr::from_ref(p).addr());
            dups.push((
                id.to_string(),
                n.pos().copied(),
                at,
                matches!(n, Node::Frontmatter(_)),
            ));
        }
    }
}
