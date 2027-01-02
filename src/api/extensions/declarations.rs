//! Merge the declarations of newly claimed extension nodes into an owned document.

use crate::api::ExtensionDeclaration;
use crate::ast::owned;

/// C2-A-017, C2-X-054: a later transform reads what this one inserts or marks by the root.
pub(super) fn declare(doc: &mut owned::Document, name: &str, slots: &[&str]) {
    let used = [super::declaration(name, slots)];
    doc.extensions = merge(&used, doc.extensions.as_deref());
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
        let Some(entry) = list.iter_mut().find(|e| e.name == declaration.name) else {
            list.push(declaration.clone());
            continue;
        };
        if entry.version == declaration.version {
            let missing = declaration.slots.iter();
            let missing: Vec<_> = missing.filter(|slot| !entry.slots.contains(slot)).collect();
            entry.slots.extend(missing.into_iter().cloned());
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Some(list)
}
