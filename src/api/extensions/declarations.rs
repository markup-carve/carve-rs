//! Merge the declarations of newly claimed extension nodes into an owned document.

use crate::api::ExtensionDeclaration;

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
