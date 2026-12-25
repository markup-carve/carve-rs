//! The losses of a tree render. They retain the template writer's message and field pointer, and the losses of a run on
//! source have their range there.

use super::{LossLocations, RenderOptions, ast, diagnostic, heading_shift, html, resolve, source};

pub(super) fn collect(
    doc: &ast::Document<'_>,
    parts: &mut html::TreeParts,
    files: Option<&resolve::files::Files<'_>>,
    opts: &RenderOptions,
    shift: Option<&heading_shift::Found>,
    source: Option<&str>,
) -> Vec<diagnostic::Diagnostic> {
    let codes = std::mem::take(&mut parts.losses);
    locate_extensions(doc, parts, files);
    let mut entries = super::tree_loss_diagnostics(doc, codes, parts, files, opts, shift);
    if let Some(text) = source.filter(|_| !entries.is_empty()) {
        locate(&mut entries, doc, parts, files, &source::Source::new(text));
    }
    if let Some(files) = files {
        name_includes(&mut entries, files);
    }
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

/// C2-N-087: a loss with a position in an included file names the includes that reach it.
fn name_includes(entries: &mut [diagnostic::Diagnostic], files: &resolve::files::Files<'_>) {
    let place = |entry: &diagnostic::Diagnostic| {
        let (file, pos) = (entry.file.clone()?, entry.pos?);
        Some((file, pos.start(), pos.end()))
    };
    let wanted: Vec<_> = entries.iter().map(place).collect();
    let keys = wanted.iter().flatten().map(|(file, start, end)| (file.as_str(), *start, *end));
    let chains = files.included_by(keys);
    for (entry, place) in entries.iter_mut().zip(&wanted) {
        if let Some((file, start, end)) = place
            && let Some(chain) = chains.get(&(file.as_str(), *start, *end))
        {
            entry.included_by.clone_from(chain);
        }
    }
}

/// The position of an extension node in a snippet copy is the one of the node it stands for.
fn locate_extensions(doc: &ast::Document<'_>, parts: &mut html::TreeParts, files: Option<&resolve::files::Files<'_>>) {
    // Without a copy every node stands for itself, and the walk over the tree finds nothing.
    let copied = crate::snippet::expand::with_side(|side| side.is_some_and(|side| !side.kept.is_empty()));
    if !copied || parts.extensions.is_empty() && !parts.destinations.iter().any(html::DestinationLoss::of_output) {
        return;
    }
    let mut losses = html::LossDetails {
        extensions: std::mem::take(&mut parts.extensions),
        destinations: std::mem::take(&mut parts.destinations),
        ..html::LossDetails::default()
    };
    crate::tree_paths::locate_losses(doc.children, &mut losses, files);
    parts.extensions = losses.extensions;
    parts.destinations = losses.destinations;
}

/// C2-W-138: gives the losses about an attribute, a destination or raw content the range of that place. The text of an
/// included file is not known here, so its losses get none.
fn locate(
    entries: &mut [diagnostic::Diagnostic],
    doc: &ast::Document<'_>,
    parts: &mut html::TreeParts,
    files: Option<&resolve::files::Files<'_>>,
    source: &source::Source<'_>,
) {
    let mut losses = html::LossDetails {
        destinations: std::mem::take(&mut parts.destinations),
        raws: std::mem::take(&mut parts.raws),
        carriers: std::mem::take(&mut parts.carriers),
        ..html::LossDetails::default()
    };
    crate::tree_paths::locate_losses(doc.children, &mut losses, files);
    let mut locations = LossLocations::default();
    let mut destinations = losses.destinations.iter();
    let mut raws = losses.raws.iter();
    let mut carriers = losses.carriers.iter();
    for entry in entries {
        let pos = match entry.code {
            "destination-denied" => destinations
                .next()
                .filter(|loss| loss.file.is_none())
                .and_then(|loss| locations.destination(loss, source).or(loss.pos)),
            "raw-format-dropped" => raws
                .next()
                .filter(|loss| loss.file.is_none())
                .and_then(|loss| loss.pos),
            "carrier-attribute-dropped" => carriers
                .next()
                .filter(|loss| loss.file.is_none())
                .and_then(|loss| locations.carriers.position(loss, source).or(loss.pos)),
            _ => None,
        };
        entry.pos = entry.pos.or(pos);
    }
    parts.destinations = losses.destinations;
    parts.raws = losses.raws;
    parts.carriers = losses.carriers;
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
