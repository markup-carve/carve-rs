//! Supplied-tree losses retain the template writer's message and field pointer.

use super::{RenderOptions, ast, diagnostic, heading_shift, html, resolve};

pub(super) fn collect(
    doc: &ast::Document<'_>,
    parts: &mut html::TreeParts,
    files: Option<&resolve::files::Files<'_>>,
    opts: &RenderOptions,
    shift: Option<&heading_shift::Found>,
) -> Vec<diagnostic::Diagnostic> {
    let codes = std::mem::take(&mut parts.losses);
    let mut entries = super::tree_loss_diagnostics(doc, codes, parts, files, opts, shift);
    // Ordinals refer to the unfiltered record, including losses the host allows.
    for (index, spelling) in parts.spellings.drain(..) {
        if let Some(entry) = entries.get_mut(index) {
            entry.message = spelling.message;
            entry.path = spelling.path;
        }
    }
    if !opts.allow_losses.is_empty() {
        entries.retain(|entry| !opts.allows_code(entry.code));
    }
    entries
}
