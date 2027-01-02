//! Merge the declarations of newly claimed extension nodes into an owned document.

use crate::api::ExtensionDeclaration;
use crate::ast::owned;

/// C2-A-017, C2-X-054: a later transform reads what this one inserts or marks by the root.
pub(super) fn declare(doc: &mut owned::Document, name: &str, slots: &[&str]) {
    let used = super::declaration(name, slots);
    doc.extensions = merge(std::slice::from_ref(&used), doc.extensions.as_deref());
    let declared = doc.extensions.iter_mut().flatten();
    for entry in declared.filter(|e| e.name == used.name && e.version == used.version) {
        if used.slots.iter().any(|slot| !entry.slots.contains(slot)) {
            // C2-X-020: the slots are read in the declared order.
            let more = std::mem::replace(&mut entry.slots, used.slots.clone());
            let more = more.into_iter().filter(|slot| !used.slots.contains(slot));
            entry.slots.extend(more);
        }
    }
}

pub(super) fn merge(
    used: &[ExtensionDeclaration],
    current: Option<&[ExtensionDeclaration]>,
) -> Option<Vec<ExtensionDeclaration>> {
    if used.is_empty() {
        return None;
    }
    let mut list = current.unwrap_or_default().to_vec();
    for declaration in used {
        if !list.iter().any(|entry| entry.name == declaration.name) {
            list.push(declaration.clone());
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Some(list)
}
