//! The losses of a tree render. They retain the template writer's message and field pointer, and the losses of a run on
//! source have their range there.

use super::{IncludeLosses, LossLocations, RenderOptions, ast, diagnostic, html, resolve, source};
use std::collections::HashMap;

pub(super) fn collect(
    doc: &ast::Document<'_>,
    parts: &mut html::TreeParts,
    files: Option<&resolve::files::Files<'_>>,
    opts: &RenderOptions,
    source: Option<&[u8]>,
) -> Vec<diagnostic::Diagnostic> {
    let codes = std::mem::take(&mut parts.losses);
    locate_extensions(doc, parts, files);
    let mut entries = super::tree_loss_diagnostics(doc, codes, parts, files, opts);
    let nodes = source.filter(|_| !entries.is_empty()).map_or_else(Vec::new, |text| {
        locate(&mut entries, doc, parts, files, &source::Source::from_bytes(text))
    });
    if let Some(files) = files {
        name_includes(&mut entries, &nodes, files);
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

/// C2-N-087: a loss with a position in an included file names the includes that reach it. `nodes` holds the range of
/// the node of each entry whose own range is only a part of it.
fn name_includes(
    entries: &mut [diagnostic::Diagnostic],
    nodes: &[Option<ast::Pos>],
    files: &resolve::files::Files<'_>,
) {
    let place = |(at, entry): (usize, &diagnostic::Diagnostic)| {
        let pos = nodes.get(at).copied().flatten().or(entry.pos)?;
        Some((entry.file.clone()?, pos.start(), pos.end()))
    };
    let wanted: Vec<_> = entries.iter().enumerate().map(place).collect();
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

/// C2-W-138: gives the losses the range of their construct, counted in the file that holds it (C2-N-063).
/// Returns the range of the node of each entry it placed.
fn locate(
    entries: &mut [diagnostic::Diagnostic],
    doc: &ast::Document<'_>,
    parts: &mut html::TreeParts,
    files: Option<&resolve::files::Files<'_>>,
    source: &source::Source<'_>,
) -> Vec<Option<ast::Pos>> {
    let mut losses = html::LossDetails {
        destinations: std::mem::take(&mut parts.destinations),
        raws: std::mem::take(&mut parts.raws),
        profiles: std::mem::take(&mut parts.profiles),
        carriers: std::mem::take(&mut parts.carriers),
        ..html::LossDetails::default()
    };
    crate::tree_paths::locate_losses(doc.children, &mut losses, files);
    let texts = files.map_or_else(HashMap::new, |files| files.sources().collect());
    let mut sources = Sources {
        top: source,
        texts,
        read: HashMap::new(),
    };
    let mut locations = LossLocations::default();
    let mut destinations = losses.destinations.iter();
    let mut raws = losses.raws.iter();
    let mut profiles = losses.profiles.iter();
    let mut carriers = losses.carriers.iter();
    let mut includes = IncludeLosses::new(&parts.includes, &parts.expanded);
    let mut nodes = Vec::with_capacity(entries.len());
    for entry in entries {
        let found = match entry.code {
            "destination-denied" => destinations.next().map(|loss| {
                let pos = sources
                    .of(loss.file.as_deref())
                    .and_then(|source| locations.destination(loss, source));
                (&loss.file, pos.or(loss.pos), loss.pos)
            }),
            "raw-format-dropped" => raws.next().map(|loss| (&loss.file, loss.pos, loss.pos)),
            "profile-construct-degraded" => profiles
                .next()
                .map(|loss| (&loss.file, loss.pos, loss.pos)),
            "carrier-attribute-dropped" => carriers.next().map(|loss| {
                let pos = sources
                    .of(loss.file.as_deref())
                    .and_then(|source| locations.carriers.position(loss, source));
                (&loss.file, pos.or(loss.pos), loss.pos)
            }),
            "derived-text-budget" => parts.derived_loss.as_ref().map(|loss| (&loss.file, loss.pos, loss.pos)),
            code => includes.next(code).map(|include| (&include.file, include.pos, include.pos)),
        };
        let found = found.filter(|_| entry.pos.is_none());
        nodes.push(found.and_then(|(_, _, node)| node));
        if let Some((file, pos, _)) = found {
            entry.pos = pos;
            entry.file.clone_from(file);
        }
    }
    parts.destinations = losses.destinations;
    parts.raws = losses.raws;
    parts.profiles = losses.profiles;
    parts.carriers = losses.carriers;
    nodes
}

/// The texts the ranges of a render are counted in, each read once.
struct Sources<'s> {
    top: &'s source::Source<'s>,
    texts: HashMap<&'s str, &'s str>,
    read: HashMap<String, source::Source<'s>>,
}

impl<'s> Sources<'s> {
    /// The source of an included file, or of the document for `None`. A supplied include has no text.
    fn of(&mut self, file: Option<&str>) -> Option<&source::Source<'s>> {
        let Some(file) = file else {
            return Some(self.top);
        };
        let text = *self.texts.get(file)?;
        Some(self.read.entry(file.to_string()).or_insert_with(|| source::Source::new(text)))
    }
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
