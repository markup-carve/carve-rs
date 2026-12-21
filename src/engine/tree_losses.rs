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

/// C2-H-205: keeps the first `max_losses` render-loss entries and returns
/// the codes of the others.
pub(super) fn cap_losses(diags: &mut Vec<diagnostic::Diagnostic>, opts: &RenderOptions) -> Vec<&'static str> {
    let mut kept = 0usize;
    let mut dropped = Vec::new();
    diags.retain(|d| {
        if d.channel != "render-loss" {
            return true;
        }
        // Expansion can add losses outside collect. C2-H-204 applies to
        // the entire record before any entry can use up the limit.
        if opts.allows_code(d.code) {
            return false;
        }
        kept += 1;
        if kept <= opts.max_losses {
            return true;
        }
        dropped.push(d.code);
        false
    });
    dropped
}
