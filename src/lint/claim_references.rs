//! C2-X-032, C2-W-107: a claim can retain a reference in an inactive
//! source slot. Its empty result field does not say the target is missing.

use super::{Diagnostic, HashMap, V};
use crate::ast::{Document, Node};
use crate::resolve::walk::Slots;

#[derive(Default)]
struct References {
    by_span: HashMap<(u32, u32), bool>,
}

fn dependent(entry: &Diagnostic) -> bool {
    matches!(
        entry.code,
        "unresolved-reference-link" | "unresolved-footnote" | "broken-crossref"
    )
}

impl References {
    fn record(&mut self, doc: &Document<'_>) {
        let mut walk = Slots::new(doc.children, ());
        while let Some((node, ())) = walk.next() {
            walk.descend(node, ());
            let resolved = match node {
                Node::Link(link) => link.href.is_some(),
                Node::Image(image) => image.src.is_some(),
                Node::Xref(xref) => xref.href.is_some(),
                Node::FootnoteRef(note) => note.number.is_some(),
                _ => continue,
            };
            if let Some(pos) = node.pos() {
                self.by_span
                    .entry((pos.start_offset, pos.end_offset))
                    .or_insert(resolved);
            }
        }
    }
}

pub(super) fn filter(out: &mut Vec<Diagnostic>, tree: V<'_>, original: Option<&Document<'_>>) {
    let (V::Doc(selected), Some(core)) = (tree, original) else {
        return;
    };
    if !out.iter().any(dependent) {
        return;
    }
    // Consult the pre-claim result only where no active copy remains.
    let mut references = References::default();
    references.record(selected);
    references.record(core);
    out.retain(|entry| {
        !dependent(entry)
            || entry.pos.is_none_or(|pos| {
                references.by_span.get(&(pos.start_offset, pos.end_offset)) != Some(&true)
            })
    });
}
