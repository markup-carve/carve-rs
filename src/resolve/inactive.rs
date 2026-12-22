//! C2-X-032, C2-W-107: a claim can leave a reference only in a slot that
//! resolution does not visit. Lint reads it against the selected document.

use super::{Index, Needs, caption_numbers, heading_ids, set, view, walk};
use crate::Arena;
use crate::ast::{Document, Node};
use crate::hash::AddrMap;
use crate::options::RenderOptions;
use crate::resolve::order::{Order, addr};

/// Fills the reference results that the slots outside the selected view lack,
/// from the ids and definitions of the resolved `doc`.
pub(crate) fn resolve_inactive<'a>(
    doc: &mut Document<'a>,
    opts: &RenderOptions,
    arena: &'a Arena,
) {
    let mut open = false;
    walk::visit_mut(doc.children, true, |node| {
        open |= unresolved(node);
        true
    });
    if !open {
        return;
    }
    let index = index(doc, opts, arena);
    let mut results = AddrMap::default();
    walk::visit_mut(doc.children, true, |node| {
        if unresolved(node) {
            index.reference(node, &mut results, arena);
            if let Some(result) = results.remove(&addr(node)) {
                set(node, &result);
            }
        }
        true
    });
}

fn index<'a, 'f>(doc: &Document<'a>, opts: &RenderOptions, arena: &'a Arena) -> Index<'a, 'f> {
    let _view = view::scope();
    let mut order = Order::build_collecting(doc, None);
    let all = order.take_found().unwrap_or_else(|| {
        let mut all = Vec::new();
        walk::every_node(&*doc.children, &mut all, 1);
        all
    });
    let mut results = AddrMap::default();
    let (ids, _) = heading_ids(
        &all,
        &order,
        opts.heading_ids,
        &mut results,
        arena,
        &mut Vec::new(),
    );
    let captions = caption_numbers(&order, opts, &mut results);
    let needs = Needs {
        headings: true,
        targets: true,
    };
    Index::new(doc, &order, &ids, &captions, needs)
}

fn unresolved(node: &Node<'_>) -> bool {
    match node {
        Node::Link(link) => link.ref_form.is_some() && link.href.is_none(),
        Node::Image(image) => image.ref_form.is_some() && image.src.is_none(),
        Node::Xref(xref) => xref.href.is_none(),
        _ => false,
    }
}
