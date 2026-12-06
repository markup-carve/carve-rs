//! The Rust engine of the Carve 0.2 markup language: parse, resolve, render
//! HTML, format, lint, import (HTML, Markdown, GFM, Djot) and export
//! (Markdown, plain text, ANSI). The crate is published as `carve-lang` and
//! imported as `carve`.
//!
//! The public library is the module [`api`]: the calls of `tooling.md`,
//! typed errors, option validation, the writer registry, the extension host
//! and the JSON boundary for bindings. [`export`] holds the Markdown,
//! plain-text and ANSI writers. Every other module and item of the crate root
//! is an engine internal that the engine's own tests reach; it is hidden from
//! the documentation and may change without notice.
//!
//! ```
//! use carve::api::{self, Options};
//!
//! let html = api::render("Hello *world*", &Options::default())?;
//! assert_eq!(html, "<p>Hello <strong>world</strong></p>");
//! # Ok::<(), carve::api::Error>(())
//! ```
//!
//! Upgrading from carve-lang 0.1: `docs/rust-engine-reference.md` maps the 0.1 calls, and
//! `docs/migrating-from-0.1.md` in the repository maps the rest of the 0.1
//! crate root and lists the results that change.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![warn(clippy::pedantic)]
// No panics on any input: the quality bar of the stage, enforced.
#![deny(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo
)]
// Parser offsets and byte markers are clearer as short names in their local scopes.
#![allow(clippy::many_single_char_names)]
// Generated schema literals use their source formatting.
#![allow(clippy::unreadable_literal)]
// Generated AST visitors and parser dispatch functions follow the schema shape.
#![allow(clippy::too_many_lines)]
// Three parser states require distinct nested option values.
#![allow(clippy::option_option)]
// Generated AST constructors preserve their current field grouping.
#![allow(clippy::inconsistent_struct_constructor)]
// Existing short names and range expressions are intentional in parser and schema code.
#![allow(
    clippy::similar_names,
    clippy::inefficient_to_string,
    clippy::range_plus_one
)]

pub mod api;
/// GFM import for a directory migration, retained from the 0.1 crate API.
pub use api::{
    try_migrate_markdown_for_directory, try_migrate_markdown_for_directory_with_destinations,
};
mod arena;
#[doc(hidden)]
pub mod ast;
#[doc(hidden)]
pub mod attr;
#[doc(hidden)]
pub mod block;
mod canonical_json;
mod canonical_speller;
#[doc(hidden)]
pub mod chars;
#[doc(hidden)]
pub mod diagnostic;
pub mod export;
mod fast_plain;
#[doc(hidden)]
pub mod hash;
mod heading_shift;
#[doc(hidden)]
pub mod html;
mod import;
#[rustfmt::skip]
mod jotdown;
#[doc(hidden)]
pub mod include;
#[doc(hidden)]
pub mod inline;
#[doc(hidden)]
pub mod lint;
#[doc(hidden)]
pub mod options;
mod owned_str;
mod pair_marks;
#[cfg(feature = "profile")]
pub mod profile;
#[doc(hidden)]
pub mod reader;
mod render_service;
#[doc(hidden)]
pub mod resolve;
mod scoped;
pub(crate) mod shared_value;
pub mod snippet;
mod social;
#[doc(hidden)]
pub mod source;
mod syntax;
#[doc(hidden)]
pub mod tables;
#[doc(hidden)]
pub mod tree;
mod tree_number;
// The read-only tree view the lint rules and the writer read.
mod view;
// The canonical Carve writer (`writer.md`), reached through `api`.
mod write;

static STANDARD_SPELLER: canonical_speller::Standard = canonical_speller::Standard;

#[doc(hidden)]
pub use arena::Arena;

// The examples in the README and the engine reference run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
#[cfg(doctest)]
#[doc = include_str!("../docs/rust-engine-reference.md")]
struct EngineReferenceExamples;
#[doc(hidden)]
pub use options::Options;

pub use api::incremental::{
    IncrementalParse, IncrementalParseError, ParserSnapshot, TextChange, parse_snapshot,
    parse_snapshot_with_identity, parse_snapshot_with_prior_tree, reparse,
};
pub use api::stream::{StreamOutcome, try_render_html_streaming};
pub use api::streaming::{StreamingSession, StreamingSnapshot};

#[doc(hidden)]
/// Parses source into the pre-resolve tree (stage parse), in `arena`. Text
/// values that are slices of the input borrow it.
///
/// # Errors
///
/// [`RenderError::TooLong`] when positions cannot fit in `u32`.
pub fn parse_in<'a>(input: &'a str, arena: &'a Arena) -> Result<ast::Document<'a>, RenderError> {
    check_source_length(input.len())?;
    let src = source::Source::new(input);
    let out = block::scan(&src);
    Ok(tree::build(&src, arena, out.events, &out.own_starts))
}

#[doc(hidden)]
/// Parses and resolves in `arena`: the tree `--tree` prints.
///
/// # Errors
///
/// [`RenderError::TooLong`] when positions cannot fit in `u32`.
pub fn parse_resolved_in<'a>(
    input: &'a str,
    opts: &Options,
    arena: &'a Arena,
) -> Result<ast::Document<'a>, RenderError> {
    let mut doc = parse_in(input, arena)?;
    resolve::resolve(&mut doc, opts, arena);
    Ok(doc)
}

fn check_source_length(len: usize) -> Result<(), RenderError> {
    if len > u32::MAX as usize {
        return Err(RenderError::TooLong {
            profile: "source",
            limit: u32::MAX as usize,
        });
    }
    Ok(())
}

#[doc(hidden)]
/// C2-B-218: parses bytes with replacement of malformed UTF-8 and original byte offsets.
///
/// # Errors
///
/// [`RenderError::TooLong`] when positions cannot fit in `u32`.
pub fn try_parse_resolved_bytes_in<'a>(
    input: &'a [u8],
    opts: &Options,
    arena: &'a Arena,
) -> Result<ast::Document<'a>, RenderError> {
    check_source_length(input.len())?;
    let src = source::Source::from_bytes(input);
    check_source_length(src.text().len())?;
    let out = block::scan(&src);
    let mut doc = tree::build(&src, arena, out.events, &out.own_starts);
    resolve::resolve(&mut doc, opts, arena);
    Ok(doc)
}

#[doc(hidden)]
/// Parses source into an owned pre-resolve tree.
///
/// # Errors
///
/// [`RenderError::TooLong`] when positions cannot fit in `u32`.
pub fn parse(input: &str) -> Result<ast::owned::Document, RenderError> {
    check_source_length(input.len())?;
    let arena = Arena::for_input(input);
    Ok(parse_in(input, &arena)?.owned_with(&owned_str::Texts::of(input)))
}

#[doc(hidden)]
/// Parses and resolves into an owned tree.
///
/// # Errors
///
/// [`RenderError::TooLong`] when positions cannot fit in `u32`.
pub fn parse_resolved(input: &str, opts: &Options) -> Result<ast::owned::Document, RenderError> {
    check_source_length(input.len())?;
    let arena = Arena::for_input(input);
    Ok(parse_resolved_in(input, opts, &arena)?.owned_with(&owned_str::Texts::of(input)))
}

/// C2-N-091: expands the snippet uses of a supplied tree in its render arena;
/// each finding names the path of the text that stands in place of its use.
pub(crate) fn expand_tree<'a>(
    doc: &mut ast::Document<'a>,
    opts: &Options,
    arena: &'a Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
) -> Option<snippet::expand::Guard> {
    let mut found = Vec::new();
    let settings = snippet::expand::Settings {
        roundtrip: opts.roundtrip,
        source_len: usize::try_from(doc.src_byte_length.unwrap_or(0)).unwrap_or(0),
        parsed: false,
        origins: false,
    };
    let guard = snippet::expand::expand(doc, arena, settings, &mut found);
    diags.extend(snippet_diagnostics(doc, &found));
    guard
}

/// The diagnostics of `found`, each with the path of the node in place of its use.
pub(crate) fn snippet_diagnostics(
    doc: &ast::Document<'_>,
    found: &[snippet::expand::Finding],
) -> Vec<diagnostic::Diagnostic> {
    if found.is_empty() {
        return Vec::new();
    }
    let targets = found.iter().map(|f| f.addr).collect();
    let paths = node_paths_by(doc.children, &targets, ast::Node::payload_addr);
    found
        .iter()
        .map(|f| {
            let mut d = f.diagnostic();
            d.path = paths.get(&f.addr).cloned();
            d
        })
        .collect()
}

#[doc(hidden)]
/// Renders a supplied tree after running resolution anew (C2-A-135).
///
/// # Errors
///
/// [`RenderError::Losses`] under `strictLosses`.
pub fn render_tree(tree: &ast::owned::Document, opts: &Options) -> Result<String, RenderError> {
    let arena = Arena::new();
    let mut doc = tree.in_arena(&arena);
    heading_shift::apply(doc.children, opts.heading_shift);
    let _snippets = expand_tree(&mut doc, opts, &arena, &mut Vec::new());
    resolve::clear_results(&mut doc);
    resolve::resolve(&mut doc, opts, &arena);
    let (html, losses) = html::render_with_losses(&doc, opts);
    let losses = unallowed(losses, opts);
    if opts.strict_losses && !losses.is_empty() {
        return Err(RenderError::Losses(losses));
    }
    Ok(html)
}

#[doc(hidden)]
/// Renders a supplied tree and returns the render-loss record (C2-T-005).
pub fn render_tree_with_diagnostics(
    tree: &ast::owned::Document,
    opts: &Options,
) -> Result<Rendered, RenderError> {
    let arena = Arena::new();
    let mut doc = tree.in_arena(&arena);
    heading_shift::apply(doc.children, opts.heading_shift);
    let mut expanded = Vec::new();
    let _snippets = expand_tree(&mut doc, opts, &arena, &mut expanded);
    let files = resolve_tree(&mut doc, opts, &arena);
    let (html, losses, derived, extension_nodes, destinations, profiles, raws) =
        html::render_tree_parts(&doc, opts, files.as_ref(), None, None, None);
    let losses = unallowed(losses, opts);
    let lost = !losses.is_empty();
    let mut diagnostics = expanded;
    diagnostics.extend(tree_loss_diagnostics(
        &doc,
        losses,
        derived,
        &TreeLossRecords {
            extension_nodes: &extension_nodes,
            destinations: &destinations,
            profiles: &profiles,
            raws: &raws,
        },
        opts,
        None,
    ));
    if opts.strict_losses {
        for diagnostic in &mut diagnostics {
            diagnostic.severity = "error";
        }
    }
    let dropped_losses = cap_losses(&mut diagnostics, opts);
    Ok(Rendered {
        html: if opts.strict_losses && lost {
            String::new()
        } else {
            html
        },
        diagnostics,
        dropped_losses,
    })
}

/// The resolved view as an owned tree, for the document transforms: its
/// snippet uses expanded (C2-N-091), with the findings of the expansion and
/// the positions of its definitions.
pub(crate) fn resolved_owned_expanded(
    tree: &ast::owned::Document,
    opts: &Options,
    diags: &mut Vec<diagnostic::Diagnostic>,
) -> (
    ast::owned::Document,
    std::collections::HashSet<String>,
    snippet::expand::Kept,
) {
    let arena = Arena::new();
    let mut doc = tree.in_arena(&arena);
    let snippets = expand_tree(&mut doc, opts, &arena, diags);
    let marks = snippet::expand::definition_marks(doc.children);
    let _ = resolve_tree_unflattened(&mut doc, opts, &arena);
    let kept = if snippets.is_some() {
        snippet::expand::keep(doc.children)
    } else {
        snippet::expand::Kept::default()
    };
    (doc.owned(), marks, kept)
}

/// Resolves a supplied tree again (C2-A-135). The children of an expanded
/// include keep their own file's definitions (C2-N-053), as in a render
/// from source, and render in its place (C2-N-075).
pub(crate) fn resolve_tree<'a>(
    doc: &mut ast::Document<'a>,
    opts: &Options,
    arena: &'a Arena,
) -> Option<resolve::files::Files<'a>> {
    resolve::clear_results(doc);
    resolve_kept(doc, opts, arena)
}

/// [`resolve_tree`] that keeps the results the tree already holds: the
/// content of an extension slot, taken from the resolved view (C2-X-053).
pub(crate) fn resolve_kept<'a>(
    doc: &mut ast::Document<'a>,
    opts: &Options,
    arena: &'a Arena,
) -> Option<resolve::files::Files<'a>> {
    // C2-H-024: the ids were made unique across the whole document, not this part of it.
    let ids = resolve::generated_ids(doc);
    let files = resolve_unflattened_kept(doc, opts, arena);
    resolve::restore_generated_ids(doc, &ids);
    let files = files?;
    if matches!(
        opts.profile,
        options::Profile::Full | options::Profile::Article
    ) {
        include::flatten(doc, arena);
    }
    Some(files)
}

/// [`resolve_tree`] with the include nodes left in place.
pub(crate) fn resolve_tree_unflattened<'a>(
    doc: &mut ast::Document<'a>,
    opts: &Options,
    arena: &'a Arena,
) -> Option<resolve::files::Files<'a>> {
    resolve::clear_results(doc);
    resolve_unflattened_kept(doc, opts, arena)
}

fn resolve_unflattened_kept<'a>(
    doc: &mut ast::Document<'a>,
    opts: &Options,
    arena: &'a Arena,
) -> Option<resolve::files::Files<'a>> {
    if !include::has_expanded(doc.children) {
        resolve::resolve(doc, opts, arena);
        return None;
    }
    let files = resolve::files::Files::build(doc, std::collections::HashMap::new());
    resolve::resolve_files(doc, opts, arena, Some(&files), &mut Vec::new());
    Some(files)
}

/// [`render_tree_with_diagnostics`] with a host's extension renderers
/// (C2-X-052), of a tree in an arena that [`resolve_tree`] resolved. Losses
/// are not refused here; the caller applies `strictLosses`.
pub(crate) fn render_arena_hooked<'a>(
    doc: &ast::Document<'a>,
    opts: &Options,
    files: Option<&resolve::files::Files<'a>>,
    hook: &dyn html::ExtensionHook,
    shift_override: Option<&heading_shift::Found>,
    source: Option<&str>,
) -> Rendered {
    let (html, losses, derived, extension_nodes, destinations, profiles, raws) =
        html::render_tree_parts(
            doc,
            opts,
            files,
            Some(hook),
            shift_override.cloned(),
            source,
        );
    let mut diagnostics = tree_loss_diagnostics(
        doc,
        unallowed(losses, opts),
        derived,
        &TreeLossRecords {
            extension_nodes: &extension_nodes,
            destinations: &destinations,
            profiles: &profiles,
            raws: &raws,
        },
        opts,
        shift_override,
    );
    if opts.strict_losses {
        for diagnostic in &mut diagnostics {
            diagnostic.severity = "error";
        }
    }
    let dropped_losses = cap_losses(&mut diagnostics, opts);
    Rendered {
        html,
        diagnostics,
        dropped_losses,
    }
}

/// C2-H-204: the losses whose code the host has not allowed.
fn unallowed(mut losses: Vec<&'static str>, opts: &Options) -> Vec<&'static str> {
    if !opts.allow_losses.is_empty() {
        losses.retain(|code| !opts.allows(code));
    }
    losses
}

/// C2-H-205: keeps the first `max_losses` render-loss entries and returns
/// the codes of the others.
fn cap_losses(diags: &mut Vec<diagnostic::Diagnostic>, opts: &Options) -> Vec<&'static str> {
    let mut kept = 0usize;
    let mut dropped = Vec::new();
    diags.retain(|d| {
        if d.channel != "render-loss" {
            return true;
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

enum PathItem<'n, 'a> {
    Array(&'n [ast::Node<'a>], String),
    One(&'n ast::Node<'a>, String),
}

fn secondary_node_paths<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &str,
    pending: &mut Vec<PathItem<'n, 'a>>,
) {
    use PathItem::{Array, One};
    match node {
        ast::Node::Admonition(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, format!("{path}/title")));
            }
        }
        ast::Node::BlockExtension(e) => pending.push(Array(e.fallback, format!("{path}/fallback"))),
        ast::Node::InlineExtension(e) => {
            if let Some(fallback) = e.fallback.as_deref() {
                pending.push(Array(fallback, format!("{path}/fallback")));
            }
        }
        ast::Node::BlockQuote(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, format!("{path}/caption")));
            }
        }
        ast::Node::Caption(e) => {
            if let Some(short) = e.short.as_deref() {
                pending.push(Array(short, format!("{path}/short")));
            }
        }
        _ => secondary_node_paths_middle(node, path, pending),
    }
}

fn secondary_node_paths_middle<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &str,
    pending: &mut Vec<PathItem<'n, 'a>>,
) {
    use PathItem::{Array, One};
    match node {
        ast::Node::Citation(e) => {
            if let Some(prefix) = e.prefix.as_deref() {
                pending.push(Array(prefix, format!("{path}/prefix")));
            }
            if let Some(suffix) = e.suffix.as_deref() {
                pending.push(Array(suffix, format!("{path}/suffix")));
            }
        }
        ast::Node::CodeBlock(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, format!("{path}/caption")));
            }
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, format!("{path}/title")));
            }
        }
        ast::Node::Directive(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, format!("{path}/title")));
            }
        }
        ast::Node::Div(e) => {
            if let Some(title) = e.title.as_deref() {
                pending.push(Array(title, format!("{path}/title")));
            }
        }
        _ => secondary_node_paths_tail(node, path, pending),
    }
}

fn secondary_node_paths_tail<'n, 'a>(
    node: &'n ast::Node<'a>,
    path: &str,
    pending: &mut Vec<PathItem<'n, 'a>>,
) {
    use PathItem::{Array, One};
    match node {
        ast::Node::FigureGroup(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, format!("{path}/caption")));
            }
        }
        ast::Node::Image(e) => {
            if let Some(description) = e.long_description.as_deref() {
                pending.push(Array(description, format!("{path}/longDescription")));
            }
        }
        ast::Node::Include(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, format!("{path}/caption")));
            }
        }
        ast::Node::Paragraph(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, format!("{path}/caption")));
            }
        }
        ast::Node::Ruby(e) => pending.push(Array(e.pairs, format!("{path}/pairs"))),
        ast::Node::RubyPair(e) => {
            pending.push(Array(e.base, format!("{path}/base")));
            pending.push(Array(e.annotation, format!("{path}/annotation")));
        }
        ast::Node::Table(e) => {
            if let Some(caption) = e.caption.as_deref() {
                pending.push(One(caption, format!("{path}/caption")));
            }
            pending.push(Array(e.columns, format!("{path}/columns")));
        }
        _ => {}
    }
}

/// The paths of the `targets` nodes, found in one walk that stops once every
/// target has its path.
fn node_paths(
    nodes: &[ast::Node<'_>],
    targets: &std::collections::HashSet<usize>,
) -> std::collections::HashMap<usize, String> {
    node_paths_by(nodes, targets, resolve::order::addr)
}

/// [`node_paths`] with the targets named by `key`.
fn node_paths_by<'a>(
    nodes: &[ast::Node<'a>],
    targets: &std::collections::HashSet<usize>,
    key: impl Fn(&ast::Node<'a>) -> usize,
) -> std::collections::HashMap<usize, String> {
    use PathItem::{Array, One};
    let mut found = std::collections::HashMap::new();
    let mut pending = if targets.is_empty() {
        Vec::new()
    } else {
        vec![Array(nodes, "/children".to_string())]
    };
    while let Some(item) = pending.pop() {
        match item {
            Array(nodes, prefix) => {
                for (i, node) in nodes.iter().enumerate().rev() {
                    pending.push(One(node, format!("{prefix}/{i}")));
                }
            }
            One(node, path) => {
                let addr = key(node);
                if targets.contains(&addr) {
                    found.entry(addr).or_insert_with(|| path.clone());
                    if found.len() == targets.len() {
                        break;
                    }
                }
                if let Some(children) = node.children() {
                    pending.push(Array(children, format!("{path}/children")));
                }
                secondary_node_paths(node, &path, &mut pending);
            }
        }
    }
    found
}

/// The renderer's records that name what each tree loss is about.
struct TreeLossRecords<'r> {
    extension_nodes: &'r [(usize, String)],
    destinations: &'r [html::DestinationLoss],
    profiles: &'r [html::ProfileLoss],
    raws: &'r [html::RawLoss],
}

fn tree_loss_diagnostics(
    doc: &ast::Document<'_>,
    losses: Vec<&'static str>,
    derived: Option<usize>,
    records: &TreeLossRecords<'_>,
    opts: &Options,
    shift_override: Option<&heading_shift::Found>,
) -> Vec<diagnostic::Diagnostic> {
    let (extension_nodes, destination_losses) = (records.extension_nodes, records.destinations);
    let shift = opts.heading_shift.to_string();
    let targets: std::collections::HashSet<usize> = extension_nodes
        .iter()
        .map(|(target, _)| *target)
        .chain(
            destination_losses
                .iter()
                .filter_map(|loss| loss.site.as_ref().map(|(target, _)| *target)),
        )
        .chain(derived)
        .collect();
    let paths = node_paths(doc.children, &targets);
    let node_path = |target: usize| paths.get(&target).cloned();
    let mut extensions = extension_nodes.iter();
    let mut destinations = destination_losses.iter();
    let mut profiles = records.profiles.iter();
    let mut raws = records.raws.iter();
    let profile_name = opts.profile.name();
    losses
        .into_iter()
        .map(|code| {
            let name = if code == "extension-fallback-rendered" {
                extensions.next()
            } else {
                None
            };
            let profile = if code == "profile-construct-degraded" {
                profiles.next()
            } else {
                None
            };
            let destination = (code == "destination-denied")
                .then(|| destinations.next())
                .flatten();
            let raw = (code == "raw-format-dropped")
                .then(|| raws.next())
                .flatten();
            let (raw_variant, raw_values) =
                loss_message(code, raw, destination, None, None, opts, None);
            let values = match (name, profile, code) {
                (Some((_, name)), _, _) => vec![("name", name.as_str())],
                (None, Some(p), _) => vec![("profile", profile_name), ("construct", p.construct)],
                (None, None, heading_shift::ABOVE_6) => vec![("shift", shift.as_str())],
                (None, None, _) => raw_values
                    .iter()
                    .map(|(key, value)| (*key, value.as_str()))
                    .collect(),
            };
            let pos = (code == heading_shift::ABOVE_6)
                .then(|| {
                    shift_override
                        .cloned()
                        .unwrap_or_else(|| heading_shift::first_above_6(doc.children, &|_| None))
                })
                .flatten()
                .and_then(|(pos, _)| pos)
                .or_else(|| profile.and_then(|p| p.pos));
            let variant = usize::from(profile.is_some_and(|p| p.nesting)).max(raw_variant);
            let file = profile.and_then(|p| p.file.as_deref());
            let mut finding = diagnostic::Diagnostic::nth(code, variant, &values, file, pos);
            if code == heading_shift::ABOVE_6 {
                finding.message = heading_shift::message(opts.heading_shift);
            }
            finding.path = match code {
                "extension-fallback-rendered" => name.and_then(|(target, _)| node_path(*target)),
                "destination-denied" => {
                    destination
                        .and_then(|loss| loss.site.as_ref())
                        .and_then(|(target, field)| {
                            node_path(*target).map(|path| format!("{path}{field}"))
                        })
                }
                "derived-text-budget" => derived.and_then(node_path),
                _ => None,
            };
            finding
        })
        .collect()
}

#[doc(hidden)]
/// Parses, resolves and renders HTML. A refused render (`try_render`)
/// gives no output, the empty string.
#[must_use]
pub fn render(input: &str, opts: &Options) -> String {
    try_render(input, opts).unwrap_or_default()
}

#[doc(hidden)]
/// Why a render returned no output.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RenderError {
    /// C2-H-163: the input is longer than the profile's `max_length` bytes.
    TooLong { profile: &'static str, limit: usize },
    /// C2-H-130: `strictLosses` and the render lost content: one code per
    /// loss, in document order.
    Losses(Vec<&'static str>),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLong { profile, limit } => write!(
                f,
                "the input is longer than the {limit} bytes the profile {profile} accepts"
            ),
            Self::Losses(codes) => write!(f, "the render lost content: {}", codes.join(", ")),
        }
    }
}

impl std::error::Error for RenderError {}

#[doc(hidden)]
/// Parses, resolves and renders HTML, or says why the render gives no
/// output: an input over `max_length` is refused before it is parsed
/// (C2-H-163), and under `strictLosses` a render loss is an error (C2-H-130).
///
/// # Errors
///
/// [`RenderError::TooLong`] and [`RenderError::Losses`].
pub fn try_render(input: &str, opts: &Options) -> Result<String, RenderError> {
    let profile = opts.profile.name();
    let limit = tables::PROFILES
        .iter()
        .find(|p| p.name == profile)
        .and_then(|p| p.max_length);
    let limit = limit.unwrap_or(u32::MAX as usize).min(u32::MAX as usize);
    if input.len() > limit {
        return Err(RenderError::TooLong { profile, limit });
    }
    if let Some(html) = fast_plain::render(input, opts) {
        #[cfg(debug_assertions)]
        {
            let arena = Arena::for_input(input);
            let generic = render_parts(
                input,
                opts,
                &arena,
                &mut Vec::new(),
                &mut RenderDetails::default(),
            );
            assert_eq!(
                generic.ok().map(|(h, _)| h).as_deref(),
                Some(html.as_str()),
                "the streaming path differs from the generic render"
            );
        }
        return Ok(html);
    }
    let arena = Arena::for_input(input);
    let mut diags = Vec::new();
    let (out, losses) = render_parts(
        input,
        opts,
        &arena,
        &mut diags,
        &mut RenderDetails::default(),
    )?;
    let unallowed = unallowed(losses, opts);
    if opts.strict_losses && !unallowed.is_empty() {
        return Err(RenderError::Losses(unallowed));
    }
    Ok(out)
}

/// Parses, expands (C2-N-006) and resolves; true in the second place when
/// the resolution order is needed, in the third when an include was expanded.
fn prepare<'a>(
    input: &'a str,
    opts: &Options,
    arena: &'a Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
) -> Result<(ast::Document<'a>, bool, Option<resolve::files::Files<'a>>), RenderError> {
    prepare_with(input, opts, arena, diags, &mut |_| {})
}

#[cfg(test)]
thread_local! {
    pub(crate) static PREPARE_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// [`prepare`] that hands the parsed tree to `before_resolve` before it is
/// resolved, so a host's claims share the one resolution (carve-rs#4366).
pub(crate) fn prepare_with<'a>(
    input: &'a str,
    opts: &Options,
    arena: &'a Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
    before_resolve: &mut dyn FnMut(&mut ast::Document<'a>),
) -> Result<(ast::Document<'a>, bool, Option<resolve::files::Files<'a>>), RenderError> {
    prepare_expanding(input, opts, arena, diags, before_resolve, None)
}

/// The snippet expansion of one render (C2-N-091): its findings, and the
/// side tables, held while the render runs.
pub(crate) type SnippetRun<'r> = (
    &'r mut Vec<snippet::expand::Finding>,
    &'r mut Option<snippet::expand::Guard>,
);

/// [`prepare_with`] that expands the snippet uses after the includes, when `snippets` is given.
pub(crate) fn prepare_expanding<'a>(
    input: &'a str,
    opts: &Options,
    arena: &'a Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
    before_resolve: &mut dyn FnMut(&mut ast::Document<'a>),
    snippets: Option<SnippetRun<'_>>,
) -> Result<(ast::Document<'a>, bool, Option<resolve::files::Files<'a>>), RenderError> {
    let src = source::Source::new(input);
    prepare_expanding_source(
        &src,
        input.len(),
        opts,
        arena,
        diags,
        before_resolve,
        snippets,
    )
}

fn prepare_expanding_source<'a>(
    src: &source::Source<'a>,
    input_len: usize,
    opts: &Options,
    arena: &'a Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
    before_resolve: &mut dyn FnMut(&mut ast::Document<'a>),
    snippets: Option<SnippetRun<'_>>,
) -> Result<(ast::Document<'a>, bool, Option<resolve::files::Files<'a>>), RenderError> {
    #[cfg(test)]
    PREPARE_COUNT.with(|count| count.set(count.get() + 1));
    check_source_length(input_len)?;
    let out = block::scan(src);
    diags.extend(
        out.findings
            .iter()
            .map(|f| diagnostic::Diagnostic::from_finding(f, src, None)),
    );
    let (mut doc, scope) = tree::build_scoped(src, arena, out.events, None);
    duplicate_definitions(&doc, src, None, diags);
    diags.extend(
        scope
            .findings
            .iter()
            .map(|f| diagnostic::Diagnostic::from_finding(f, src, None)),
    );
    let expanded = opts.includes.is_some();
    // Includes and snippet uses both open with `{{`.
    let braces = src.text().contains("{{");
    let mut included_sources = std::collections::HashMap::new();
    if let Some(cfg) = &opts.includes {
        if braces {
            included_sources = include::expand(&mut doc, &scope, cfg, opts, arena, diags);
        }
    } else if braces {
        include::no_resolver(doc.children, diags);
    }
    if expanded && braces {
        cross_file_snippet_duplicates(&doc, src, &included_sources, diags);
    }
    if let Some((found, guard)) = snippets
        && braces
    {
        let settings = snippet::expand::Settings {
            roundtrip: opts.roundtrip,
            source_len: input_len,
            parsed: true,
            origins: false,
        };
        *guard = snippet::expand::expand(&mut doc, arena, settings, found);
    }
    let files = (expanded && braces).then(|| resolve::files::Files::build(&doc, included_sources));
    before_resolve(&mut doc);
    let mut dups = Vec::new();
    let ordered = resolve::resolve_files(&mut doc, opts, arena, files.as_ref(), &mut dups);
    for (id, pos, at, key) in dups {
        let file = files.as_ref().and_then(|f| f.file_at(at));
        let pos = if let Some(name) = file {
            files
                .as_ref()
                .and_then(|f| f.sources().find(|(id, _)| *id == name))
                .and_then(|(_, text)| key_range(&source::Source::new(text), &id, pos, key))
                .or(pos)
        } else {
            key_range(src, &id, pos, key).or(pos)
        };
        let mut diagnostic =
            diagnostic::Diagnostic::new("duplicate-id", &[("explicit", &id)], file, pos);
        if file.is_some() {
            diagnostic.included_by = files.as_ref().map(|f| f.chain_at(at)).unwrap_or_default();
        }
        diags.push(diagnostic);
    }
    if expanded {
        doc.stages = Some(&resolve::STAGES_EXPANDED);
    }
    Ok((doc, ordered, files))
}

pub(crate) fn parse_diagnostics(input: &str, opts: &Options) -> Vec<diagnostic::Diagnostic> {
    let arena = Arena::for_input(input);
    let mut diagnostics = Vec::new();
    let _ = prepare(input, opts, &arena, &mut diagnostics);
    diagnostics
}

/// The resolved tree of `input` as JSON, read with the link keys `keys` and the
/// `terms` (sorted) of a document around it in scope (C2-W-089).
#[allow(clippy::implicit_hasher)] // the inline pass reads a `HashSet<String>`
pub(crate) fn tree_value_in_context(
    input: &str,
    keys: &std::collections::HashSet<String>,
    terms: &[(String, String)],
) -> Option<serde_json::Value> {
    check_source_length(input.len()).ok()?;
    let arena = Arena::for_input(input);
    let src = source::Source::new(input);
    let out = block::scan(&src);
    let (mut doc, _) = tree::build_layered(&src, &arena, out.events, Some(keys), terms);
    resolve::resolve_files(&mut doc, &Options::default(), &arena, None, &mut Vec::new());
    Some(tree_value(&doc))
}

/// The value of [`tree_json`], without the text round trip.
pub(crate) fn tree_json_value(input: &str, opts: &Options) -> Option<serde_json::Value> {
    tree_value_and_diagnostics(input, opts, opts, true).0
}

/// The value of [`tree_json`] under `tree_opts` and the [`parse_diagnostics`]
/// under `opts`, from one parse when `same` says both parse alike.
pub(crate) fn tree_value_and_diagnostics(
    input: &str,
    tree_opts: &Options,
    opts: &Options,
    same: bool,
) -> (Option<serde_json::Value>, Vec<diagnostic::Diagnostic>) {
    let arena = Arena::for_input(input);
    let mut diagnostics = Vec::new();
    let prepared = prepare(input, tree_opts, &arena, &mut diagnostics);
    let value = prepared.ok().map(|(doc, _, files)| {
        if files.is_none() && tree_opts.includes.is_none() {
            tree_value(&doc)
        } else {
            stamped_value(&doc)
        }
    });
    if !same {
        diagnostics = parse_diagnostics(input, opts);
    }
    (value, diagnostics)
}

/// [`tree_value_and_diagnostics`] with the tree handed to `f` as a lint view of
/// the parsed document instead of a `serde_json::Value` copy.
pub(crate) fn with_lint_tree<R>(
    input: &str,
    tree_opts: &Options,
    opts: &Options,
    same: bool,
    f: impl for<'t> FnOnce(Option<view::V<'t>>, &'t Arena) -> R,
) -> (R, Vec<diagnostic::Diagnostic>) {
    let arena = Arena::for_input(input);
    let mut diagnostics = Vec::new();
    let prepared = prepare(input, tree_opts, &arena, &mut diagnostics);
    let result = match prepared {
        Ok((doc, _, None)) => f(Some(view::V::Doc(arena.alloc(doc))), &arena),
        Ok((doc, _, Some(_))) => {
            let value = arena.json(stamped_value(&doc));
            f(Some(view::V::Json(value)), &arena)
        }
        Err(_) => f(None, &arena),
    };
    if !same {
        diagnostics = parse_diagnostics(input, opts);
    }
    (result, diagnostics)
}

/// [`parse_diagnostics`] under `opts`, with the expanded document handed to `f` as a view.
pub(crate) fn with_expanded_tree<R>(
    input: &str,
    opts: &Options,
    f: impl for<'t> FnOnce(Option<view::V<'t>>) -> R,
) -> (R, Vec<diagnostic::Diagnostic>) {
    let arena = Arena::for_input(input);
    let mut diagnostics = Vec::new();
    let result = match prepare(input, opts, &arena, &mut diagnostics) {
        Ok((doc, _, _)) => f(Some(view::V::Doc(arena.alloc(doc)))),
        Err(_) => f(None),
    };
    (result, diagnostics)
}

/// C2-B-083, C2-B-085: only the first definition of each label wins.
pub(crate) fn duplicate_definitions(
    doc: &ast::Document<'_>,
    src: &source::Source<'_>,
    file: Option<&str>,
    diags: &mut Vec<diagnostic::Diagnostic>,
) {
    let mut links = std::collections::HashSet::new();
    let mut abbreviations = std::collections::HashSet::new();
    let mut footnotes = std::collections::HashSet::new();
    let mut snippets = std::collections::HashSet::new();
    for node in doc.children.iter() {
        // C2-N-090: a later definition of a snippet name reports at its `$` and name.
        if let ast::Node::SnippetDefinition(x) = node {
            if !snippets.insert(x.name) {
                let pos = x.pos.and_then(|p| {
                    let marker = format!("{{${}", x.name);
                    let at = p.start() + src.text().get(p.start()..)?.find(&marker)?;
                    Some(src.pos(at + 1, at + 2 + x.name.len()))
                });
                diags.push(diagnostic::Diagnostic::new(
                    "duplicate-snippet",
                    &[("name", x.name)],
                    file,
                    pos,
                ));
            }
            continue;
        }
        let code = match node {
            ast::Node::LinkReferenceDefinition(x)
                if !links.insert(crate::chars::fold_label(x.key)) =>
            {
                "duplicate-link-reference-definition"
            }
            ast::Node::AbbreviationDef(x)
                if !abbreviations.insert(crate::chars::fold_label(x.key)) =>
            {
                "duplicate-abbreviation-definition"
            }
            ast::Node::Footnote(x) if !footnotes.insert(crate::chars::fold_label(x.key)) => {
                "duplicate-footnote-definition"
            }
            _ => continue,
        };
        let pos = node.pos().copied().map(|p| {
            if code == "duplicate-footnote-definition" {
                let (start, end) = src.line_range(p.start_line.saturating_sub(1) as usize);
                let marker_end = src
                    .text()
                    .get(start..end)
                    .and_then(|line| {
                        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                        block::shapes::footnote_marker_len(&line[indent..])
                            .map(|marker| start + indent + marker)
                    })
                    .unwrap_or(end);
                src.pos(p.start(), marker_end)
            } else {
                p
            }
        });
        let values = match node {
            ast::Node::Footnote(x) => vec![("label", x.key)],
            _ => Vec::new(),
        };
        diags.push(diagnostic::Diagnostic::new(code, &values, file, pos));
    }
}

/// C2-N-090: a definition that loses to one of another file of the expansion;
/// a later one of the same file is reported by [`duplicate_definitions`].
fn cross_file_snippet_duplicates(
    doc: &ast::Document<'_>,
    src: &source::Source<'_>,
    sources: &std::collections::HashMap<&str, &str>,
    diags: &mut Vec<diagnostic::Diagnostic>,
) {
    // The include each name's winner stands in, 0 for the top: a file included twice repeats its definitions.
    let mut first: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    snippet::expand::registry_walk(doc.children, 0, None, &mut |d, include, file| match first
        .get(d.name)
    {
        None => {
            first.insert(d.name, include);
        }
        Some(winner) if *winner != include => {
            let text = file.and_then(|f| sources.get(f).copied());
            let own = text.map(source::Source::new);
            let at = own.as_ref().unwrap_or(src);
            let pos = d.pos.and_then(|p| {
                let marker = format!("{{${}", d.name);
                let start = p.start() + at.text().get(p.start()..)?.find(&marker)?;
                Some(at.pos(start + 1, start + 2 + d.name.len()))
            });
            diags.push(diagnostic::Diagnostic::new(
                "duplicate-snippet",
                &[("name", d.name)],
                file,
                pos,
            ));
        }
        Some(_) => {}
    });
}

/// C2-A-218: a metadata key is authored by its attribute line, so its range
/// starts at the opening brace.
fn key_range(
    src: &source::Source<'_>,
    id: &str,
    pos: Option<ast::Pos>,
    key: bool,
) -> Option<ast::Pos> {
    let range = id_range(src, id, pos)?;
    let start = range.start_offset as usize;
    if key && start > 0 && src.text().as_bytes().get(start - 1) == Some(&b'{') {
        return Some(src.pos(start - 1, range.end_offset as usize));
    }
    Some(range)
}

fn id_range(src: &source::Source<'_>, id: &str, pos: Option<ast::Pos>) -> Option<ast::Pos> {
    let pos = pos?;
    if let Some(range) = id_attribute_range(src, id, pos.start(), pos.end()) {
        return Some(range);
    }
    let previous = pos.start_line.saturating_sub(2) as usize;
    let (start, end) = src.line_range(previous);
    let line = src.text().get(start..end)?;
    if line.trim_start_matches([' ', '\t']).starts_with('{') {
        return id_attribute_range(src, id, start, end);
    }
    None
}

fn id_attribute_range(
    src: &source::Source<'_>,
    id: &str,
    start: usize,
    end: usize,
) -> Option<ast::Pos> {
    let raw = src.text().get(start..end)?;
    let first_line_end = raw.find('\n').unwrap_or(raw.len());
    let mut on_first_line = None;
    let mut last = None;
    for (open, _) in raw.match_indices('{') {
        let Some((block, close)) = attr::parse_block(raw, open) else {
            continue;
        };
        if block.attrs.id.as_deref() != Some(id) {
            continue;
        }
        let body = raw.get(open + 1..close - 1)?;
        if let Some((from, to)) = authored_id_token(body) {
            let range = src.pos(start + open + 1 + from, start + open + 1 + to);
            if open < first_line_end && on_first_line.is_none() {
                on_first_line = Some(range);
            }
            last = Some(range);
        }
    }
    if raw.contains('\n') && !raw.starts_with('[') {
        on_first_line.or(last)
    } else {
        last
    }
}

fn authored_id_token(body: &str) -> Option<(usize, usize)> {
    let bytes = body.as_bytes();
    let mut index = 0;
    let mut found = None;
    while index < bytes.len() {
        while bytes.get(index) == Some(&b' ') {
            index += 1;
        }
        let start = index;
        let mut quote = None;
        let mut escaped = false;
        while let Some(&byte) = bytes.get(index) {
            if byte == b' ' && quote.is_none() {
                break;
            }
            if matches!(byte, b'"' | b'\'') && !escaped {
                if quote == Some(byte) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(byte);
                }
            }
            escaped = byte == b'\\' && !escaped;
            index += 1;
        }
        if start == index {
            break;
        }
        let token = body.get(start..index)?;
        if token.starts_with('#')
            || token
                .split_once('=')
                .is_some_and(|(key, _)| key.eq_ignore_ascii_case("id"))
        {
            found = Some((start, index));
        }
    }
    found
}

/// `places` gets the file and the path of each unexpanded include.
#[derive(Default)]
struct RenderDetails {
    places: Vec<(Option<String>, String, Option<ast::Pos>)>,
    losses: html::LossDetails,
    included_sources: std::collections::HashMap<String, String>,
    /// C2-N-087: the include chain of each loss position, by file and range.
    chains: std::collections::HashMap<(String, usize, usize), Vec<diagnostic::IncludeSite>>,
}

impl RenderDetails {
    fn record_chains(&mut self, files: &resolve::files::Files<'_>) {
        let l = &self.losses;
        let places = l
            .raws
            .iter()
            .map(|r| (&r.file, r.pos))
            .chain(l.destinations.iter().map(|d| (&d.file, d.pos)))
            .chain(l.carriers.iter().map(|c| (&c.file, c.pos)))
            .chain(l.profiles.iter().map(|p| (&p.file, p.pos)))
            .chain(l.shift.iter().map(|s| (&s.1, s.0)))
            .chain(self.places.iter().map(|p| (&p.0, p.2)))
            .filter_map(|(file, pos)| Some((file.as_deref()?, pos?.start(), pos?.end())));
        self.chains = files
            .included_by(places)
            .into_iter()
            .map(|((f, s, e), chain)| ((f.to_string(), s, e), chain))
            .collect();
    }

    fn chain(&self, file: Option<&str>, pos: Option<ast::Pos>) -> Vec<diagnostic::IncludeSite> {
        file.zip(pos)
            .and_then(|(f, p)| self.chains.get(&(f.to_string(), p.start(), p.end())))
            .cloned()
            .unwrap_or_default()
    }
}

fn render_parts(
    input: &str,
    opts: &Options,
    arena: &Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
    details: &mut RenderDetails,
) -> Result<(String, Vec<&'static str>), RenderError> {
    // C2-H-208: after includes, before the first transform; resolution reads no level.
    let mut found = Vec::new();
    let mut guard = None;
    let prepared = prepare_expanding(
        input,
        opts,
        arena,
        diags,
        &mut |doc| {
            heading_shift::apply(doc.children, opts.heading_shift);
        },
        Some((&mut found, &mut guard)),
    );
    diags.extend(found.iter().map(snippet::expand::Finding::diagnostic));
    let (mut doc, ordered, files) = prepared?;
    include::unexpanded(doc.children, None, &mut details.places);
    if let Some(files) = files {
        details.included_sources.extend(
            files
                .sources()
                .map(|(id, text)| (id.to_string(), text.to_string())),
        );
        let extra = if opts.roundtrip {
            include::roundtrip_losses(doc.children)
        } else {
            Vec::new()
        };
        if matches!(
            opts.profile,
            options::Profile::Full | options::Profile::Article
        ) {
            include::flatten(&mut doc, arena);
        }
        let src = source::Source::new(input);
        let (out, mut losses) =
            html::render_files(&doc, opts, src.text(), &files, Some(&mut details.losses));
        details.record_chains(&files);
        losses.extend(extra);
        return Ok((out, losses));
    }
    let (out, losses) = if opts.profile != options::Profile::Full && input.contains('\0') {
        let src = source::Source::new(input);
        html::render_mapped_source(
            &doc,
            opts,
            src.render_view(),
            ordered,
            Some(&mut details.losses),
        )
    } else {
        // Key-value attributes come only from attribute blocks of the source.
        let key_values = input.contains('{');
        html::render_source(
            &doc,
            opts,
            input,
            ordered,
            Some(&mut details.losses),
            key_values,
        )
    };
    Ok((out, losses))
}

#[doc(hidden)]
/// The HTML of a render and the findings of its parse and its render.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Rendered {
    pub html: String,
    pub diagnostics: Vec<diagnostic::Diagnostic>,
    /// C2-H-205: the codes of the render losses past `max_losses`, in order.
    pub dropped_losses: Vec<&'static str>,
}

impl Rendered {
    /// The codes of the findings, in order.
    #[must_use]
    pub fn codes(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .map(|d| d.code.to_string())
            .collect()
    }
}

#[doc(hidden)]
/// Renders as [`render`] does and returns the findings of the parse
/// channel (C2-N-061) and the render losses (C2-H-130) beside the HTML.
#[must_use]
pub fn render_with_diagnostics(input: &str, opts: &Options) -> Rendered {
    let arena = Arena::for_input(input);
    let mut diags = Vec::new();
    let mut details = RenderDetails::default();
    let html = match render_parts(input, opts, &arena, &mut diags, &mut details) {
        Ok((html, losses)) => {
            diags.extend(loss_diagnostics(input, opts, &diags, &details, &losses));
            if opts.strict_losses && !unallowed(losses, opts).is_empty() {
                String::new()
            } else {
                html
            }
        }
        Err(_) => String::new(),
    };
    let dropped_losses = cap_losses(&mut diags, opts);
    Rendered {
        html,
        diagnostics: diags,
        dropped_losses,
    }
}

fn loss_diagnostics(
    input: &str,
    opts: &Options,
    parse_diags: &[diagnostic::Diagnostic],
    details: &RenderDetails,
    losses: &[&'static str],
) -> Vec<diagnostic::Diagnostic> {
    let mut places = details.places.iter().cloned();
    let source = source::Source::new(input);
    let mut raw_losses = details.losses.raws.iter();
    let mut destination_losses = details.losses.destinations.iter();
    let mut carrier_losses = details.losses.carriers.iter();
    let mut profile_losses = details.losses.profiles.iter();
    let mut carrier_cursors = std::collections::HashMap::new();
    let included_sources = &details.included_sources;
    let loss_diags: Vec<_> = losses
        .iter()
        .filter_map(|c| {
            // C2-N-063: the loss of an unexpanded include names its file.
            let (include_file, include_path, include_pos) = if *c == "include-unresolved" {
                places
                    .next()
                    .map_or((None, None, None), |(f, p, pos)| (f, Some(p), pos))
            } else {
                (None, None, None)
            };
            let profile = if *c == "profile-construct-degraded" {
                profile_losses.next()
            } else {
                None
            };
            let raw = if *c == "raw-format-dropped" {
                raw_losses.next()
            } else {
                None
            };
            let destination = if *c == "destination-denied" {
                destination_losses.next()
            } else {
                None
            };
            let carrier = if *c == "carrier-attribute-dropped" {
                carrier_losses.next()
            } else {
                None
            };
            let shift = (*c == heading_shift::ABOVE_6)
                .then_some(details.losses.shift.as_ref())
                .flatten();
            let file = include_file.or_else(|| {
                raw.and_then(|r| r.file.clone())
                    .or_else(|| destination.and_then(|d| d.file.clone()))
                    .or_else(|| carrier.and_then(|c| c.file.clone()))
                    .or_else(|| profile.and_then(|p| p.file.clone()))
                    .or_else(|| shift.and_then(|s| s.1.clone()))
            });
            let included_source = file
                .as_deref()
                .and_then(|id| included_sources.get(id))
                .map(|text| source::Source::new(text));
            let loss_source = included_source.as_ref().unwrap_or(&source);
            let record = LossPosition {
                raw,
                include_pos,
                profile,
                destination,
                carrier,
                file: file.as_deref(),
            };
            let pos = render_loss_position(
                c,
                &source,
                loss_source,
                opts,
                parse_diags,
                &record,
                &mut carrier_cursors,
            );
            let pos = shift.map_or(pos, |s| s.0);
            let (variant, values) =
                loss_message(c, raw, destination, carrier, profile, opts, include_path);
            let values: Vec<_> = values
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            let mut diagnostic =
                diagnostic::Diagnostic::nth(c, variant, &values, file.as_deref(), pos);
            let at = record.recorded().or_else(|| shift.and_then(|s| s.0));
            diagnostic.included_by = details.chain(file.as_deref(), at);
            if *c == heading_shift::ABOVE_6 {
                diagnostic.message = heading_shift::message(opts.heading_shift);
            }
            if opts.strict_losses {
                diagnostic.severity = "error";
            }
            (!opts.allows(c) || opts.allow_losses.is_empty()).then_some(diagnostic)
        })
        .collect();
    loss_diags
}

struct LossPosition<'a> {
    raw: Option<&'a html::RawLoss>,
    include_pos: Option<ast::Pos>,
    profile: Option<&'a html::ProfileLoss>,
    destination: Option<&'a html::DestinationLoss>,
    carrier: Option<&'a html::CarrierLoss>,
    file: Option<&'a str>,
}

impl LossPosition<'_> {
    /// The position the loss record itself carries, before any source lookup.
    fn recorded(&self) -> Option<ast::Pos> {
        self.include_pos
            .or_else(|| self.raw.and_then(|r| r.pos))
            .or_else(|| self.destination.and_then(|d| d.pos))
            .or_else(|| self.carrier.and_then(|c| c.pos))
            .or_else(|| self.profile.and_then(|p| p.pos))
    }
}

fn render_loss_position(
    code: &str,
    source: &source::Source<'_>,
    loss_source: &source::Source<'_>,
    opts: &Options,
    parse_diags: &[diagnostic::Diagnostic],
    record: &LossPosition<'_>,
    carrier_cursors: &mut std::collections::HashMap<(Option<String>, u32, u32), usize>,
) -> Option<ast::Pos> {
    record
        .raw
        .and_then(|r| r.pos)
        .or(record.include_pos)
        .or_else(|| record.profile.and_then(|p| p.pos))
        .or_else(|| {
            record
                .destination
                .and_then(|d| destination_loss_position(loss_source, d))
        })
        .or_else(|| record.destination.and_then(|d| d.pos))
        .or_else(|| {
            record
                .carrier
                .and_then(|c| carrier_loss_position(loss_source, c, carrier_cursors))
        })
        .or_else(|| record.carrier.and_then(|c| c.pos))
        .or_else(|| {
            record
                .file
                .is_none()
                .then(|| loss_position(code, source, opts, parse_diags))
                .flatten()
        })
}

fn destination_loss_position(
    source: &source::Source<'_>,
    loss: &html::DestinationLoss,
) -> Option<ast::Pos> {
    let node = loss.pos?;
    let start = usize::try_from(node.start_offset).ok()?;
    let end = usize::try_from(node.end_offset).ok()?;
    let raw = source.text().get(start..end)?;
    let at = if loss.attribute {
        raw.rfind(&loss.value)?
    } else if let Some(mark) = raw.rfind("](") {
        let from = mark + 2;
        let to = from + raw.get(from..)?.find(')')?;
        from + raw.get(from..to)?.find(&loss.value)?
    } else {
        raw.find(&loss.value)?
    } + start;
    Some(source.pos(at, at + loss.value.len()))
}

fn carrier_loss_position(
    source: &source::Source<'_>,
    loss: &html::CarrierLoss,
    cursors: &mut std::collections::HashMap<(Option<String>, u32, u32), usize>,
) -> Option<ast::Pos> {
    let node = loss.pos?;
    let id = (loss.file.clone(), node.start_offset, node.end_offset);
    let cursor = cursors.get(&id).copied().unwrap_or(0);
    let at = loss.regions.iter().find_map(|(from, to)| {
        let start = usize::try_from(*from).ok()?.max(cursor);
        let end = usize::try_from(*to).ok()?;
        source
            .text()
            .get(start..end)?
            .find(&loss.key)
            .map(|at| at + start)
    })?;
    let end = usize::try_from(node.end_offset).ok()?;
    let tail = source.text().get(at..end)?;
    let length = if tail.get(loss.key.len()..)?.starts_with('=') {
        tail.find([' ', '\t', '\n', '}']).unwrap_or(tail.len())
    } else {
        loss.key.len()
    };
    cursors.insert(id, at + length);
    Some(source.pos(at, at + length))
}

fn loss_message(
    code: &str,
    raw: Option<&html::RawLoss>,
    destination: Option<&html::DestinationLoss>,
    carrier: Option<&html::CarrierLoss>,
    profile: Option<&html::ProfileLoss>,
    opts: &Options,
    include_path: Option<String>,
) -> (usize, Vec<(&'static str, String)>) {
    match code {
        "include-unresolved" => (0, vec![("path", include_path.unwrap_or_default())]),
        heading_shift::ABOVE_6 => (0, vec![("shift", opts.heading_shift.to_string())]),
        "profile-construct-degraded" => (
            usize::from(profile.is_some_and(|p| p.nesting)),
            vec![
                ("profile", opts.profile.name().to_string()),
                ("construct", profile.map_or("", |p| p.construct).to_string()),
            ],
        ),
        "carrier-attribute-dropped" => {
            let key = carrier.map_or_else(String::new, |loss| loss.key.clone());
            (0, vec![("key", key)])
        }
        "destination-denied" => (
            usize::from(destination.is_some_and(|d| d.image)),
            Vec::new(),
        ),
        "raw-format-dropped" => (
            0,
            vec![
                ("kind", raw.map_or("", |r| r.kind).to_string()),
                ("format", raw.map_or("", |r| r.format.as_str()).to_string()),
                ("target", "HTML".to_string()),
            ],
        ),
        _ => (0, Vec::new()),
    }
}

fn loss_position(
    code: &str,
    source: &source::Source<'_>,
    opts: &Options,
    parse_diags: &[diagnostic::Diagnostic],
) -> Option<ast::Pos> {
    let text = source.text();
    let span = match code {
        "carrier-attribute-dropped" => {
            let start = text.find("data-carve-")?;
            let len = text
                .get(start..)?
                .bytes()
                .take_while(|b| !matches!(b, b' ' | b'\t' | b'}'))
                .count();
            (start, start + len)
        }
        "destination-denied" => {
            let start = text.find("](")? + 2;
            let end = start + text.get(start..)?.find(')')?;
            (start, end)
        }
        "raw-format-dropped" => return raw_loss_position(source, parse_diags),
        "profile-construct-degraded" => {
            let start = text.find(|c: char| !c.is_whitespace())?;
            (start, start + 1)
        }
        "include-unresolved" | "include-expanded-roundtrip" => {
            let start = text.find("{{")?;
            (start, start + 2)
        }
        "derived-text-budget" => return derived_overflow_pos(text, opts),
        _ => return None,
    };
    Some(source.pos(span.0, span.1))
}

fn raw_loss_position(
    source: &source::Source<'_>,
    parse_diags: &[diagnostic::Diagnostic],
) -> Option<ast::Pos> {
    if let Some(pos) = parse_diags
        .iter()
        .find(|d| d.code == "unclosed-code-fence")
        .and_then(|d| d.pos)
    {
        return Some(pos);
    }
    let start = source.text().find('`')?;
    Some(source.pos(start, start + 1))
}

fn derived_overflow_pos(input: &str, opts: &Options) -> Option<ast::Pos> {
    let arena = Arena::for_input(input);
    let doc = parse_resolved_in(input, opts, &arena).ok()?;
    let order = resolve::order::Order::build(&doc);
    let mut definitions = std::collections::HashMap::new();
    for node in doc.children.iter() {
        if let ast::Node::AbbreviationDef(def) = node {
            definitions.entry(def.key).or_insert(def.expansion);
        }
    }
    let mut remaining =
        tables::DERIVED_TEXT_BYTES.max(input.len().saturating_mul(tables::DERIVED_TEXT_FACTOR));
    for visit in order.visits {
        if let ast::Node::Abbreviation(abbr) = visit.node
            && let Some(expansion) = definitions.get(abbr.key).copied().or(abbr.expansion)
        {
            if expansion.len() > remaining {
                return abbr.pos;
            }
            remaining -= expansion.len();
        }
    }
    None
}

#[doc(hidden)]
/// C2-N-083: the dependencies of a document: its include nodes in tree
/// order, each with its path as written, its including file and, when the
/// file was read, its id. With no resolver every directive is unread.
#[must_use]
pub fn dependencies(input: &str, opts: &Options) -> Vec<include::Dependency> {
    let arena = Arena::for_input(input);
    let mut out = Vec::new();
    if let Ok((doc, _, _)) = prepare(input, opts, &arena, &mut Vec::new()) {
        let top = opts.includes.as_ref().and_then(|c| c.file.as_deref());
        include::dependencies(doc.children, top, &mut out);
    }
    out
}

#[doc(hidden)]
/// The JSON of the expanded and resolved tree (C2-A-165), every position of
/// an included node naming its file (C2-N-019).
#[must_use]
pub fn tree_json(input: &str, opts: &Options) -> String {
    let arena = Arena::for_input(input);
    let Ok((doc, _, files)) = prepare(input, opts, &arena, &mut Vec::new()) else {
        return String::new();
    };
    if files.is_none() && opts.includes.is_none() {
        return to_json(&doc);
    }
    tree_number::to_string(&stamped_value(&doc))
}

#[doc(hidden)]
/// [`tree_json`] together with the owned tree of the same parse, for a
/// caller that needs both without reading its own output back through the
/// tree reader. `None` where [`tree_json`] gives no tree.
#[must_use]
pub fn tree_parts(input: &str, opts: &Options) -> Option<(String, ast::owned::Document)> {
    let (json, doc, _) = tree_parts_with_sources(input, opts, &mut Vec::new())?;
    Some((json.unwrap_or_else(|| owned_json(&doc)), doc))
}

/// The parsed tree and the source of each expanded include, keyed by file id.
/// The JSON is only built where it differs from the owned tree's own
/// encoding ([`owned_json`]): with includes, whose file stamps the owned tree
/// lacks.
#[must_use]
pub(crate) fn tree_parts_with_sources(
    input: &str,
    opts: &Options,
    diags: &mut Vec<diagnostic::Diagnostic>,
) -> Option<(
    Option<String>,
    ast::owned::Document,
    std::collections::HashMap<String, String>,
)> {
    let arena = Arena::for_input(input);
    let (doc, _, files) = prepare(input, opts, &arena, diags).ok()?;
    let sources = files
        .as_ref()
        .map_or_else(std::collections::HashMap::new, |f| {
            f.sources()
                .map(|(id, text)| (id.to_string(), text.to_string()))
                .collect()
        });
    // Without an expanded include there is no file to stamp.
    if files.is_none() {
        return Some((None, doc.owned_with(&owned_str::Texts::of(input)), sources));
    }
    let mut v = stamped_value(&doc);
    let json = tree_number::to_string(&v);
    if let Some(m) = v.as_object_mut() {
        m.remove("type");
    }
    // The JSON keeps file stamps for the claim pass; the owned tree keeps the
    // resolved structure for rendering.
    let owned = serde_json::from_value(v).ok()?;
    Some((Some(json), owned, sources))
}

/// The byte-source counterpart used when a resolver must also run for
/// malformed UTF-8. Source keeps positions in the original byte stream.
pub(crate) fn tree_parts_with_sources_bytes(
    input: &[u8],
    opts: &Options,
    diags: &mut Vec<diagnostic::Diagnostic>,
) -> Option<(
    Option<String>,
    ast::owned::Document,
    std::collections::HashMap<String, String>,
)> {
    let arena = Arena::new();
    let src = source::Source::from_bytes(input);
    check_source_length(src.text().len()).ok()?;
    let (doc, _, files) =
        prepare_expanding_source(&src, input.len(), opts, &arena, diags, &mut |_| {}, None).ok()?;
    let sources = files
        .as_ref()
        .map_or_else(std::collections::HashMap::new, |f| {
            f.sources()
                .map(|(id, text)| (id.to_string(), text.to_string()))
                .collect()
        });
    if files.is_none() {
        return Some((None, doc.owned(), sources));
    }
    let mut v = stamped_value(&doc);
    let json = tree_number::to_string(&v);
    if let Some(m) = v.as_object_mut() {
        m.remove("type");
    }
    let owned = serde_json::from_value(v).ok()?;
    Some((Some(json), owned, sources))
}

pub(crate) fn stamped_value(doc: &ast::Document<'_>) -> serde_json::Value {
    let mut v = serde_json::to_value(doc).unwrap_or_default();
    if let Some(m) = v.as_object_mut() {
        m.insert("type".into(), "document".into());
    }
    include::stamp_files(&mut v, None);
    v
}

#[doc(hidden)]
/// C2-B-218: renders bytes after replacing malformed UTF-8 subparts.
///
/// # Errors
///
/// [`RenderError::TooLong`] and [`RenderError::Losses`].
pub fn try_render_bytes(input: &[u8], opts: &Options) -> Result<String, RenderError> {
    check_source_length(input.len())?;
    if let Ok(valid) = std::str::from_utf8(input) {
        return try_render(valid, opts);
    }
    let profile = opts.profile.name();
    let limit = tables::PROFILES
        .iter()
        .find(|p| p.name == profile)
        .and_then(|p| p.max_length)
        .unwrap_or(u32::MAX as usize)
        .min(u32::MAX as usize);
    if input.len() > limit {
        return Err(RenderError::TooLong { profile, limit });
    }
    let src = source::Source::from_bytes(input);
    let arena = Arena::for_input(src.text());
    let out = block::scan(&src);
    let mut doc = tree::build(&src, &arena, out.events, &out.own_starts);
    heading_shift::apply(doc.children, opts.heading_shift);
    let ordered = resolve::resolve_ordered(&mut doc, opts, &arena);
    let (out, losses) = html::render_mapped_source(&doc, opts, src.render_view(), ordered, None);
    let losses = unallowed(losses, opts);
    if opts.strict_losses && !losses.is_empty() {
        return Err(RenderError::Losses(losses));
    }
    Ok(out)
}

#[doc(hidden)]
/// The JSON of a tree (C2-A-165).
#[must_use]
pub fn to_json(doc: &ast::Document<'_>) -> String {
    tree_number::to_string(&Root::Document(doc))
}

/// [`to_json`] of the owned copy of a tree with members in canonical order
/// (C2-A-217).
#[must_use]
pub(crate) fn owned_json(doc: &ast::owned::Document) -> String {
    #[derive(serde::Serialize)]
    #[serde(tag = "type")]
    enum Root<'r> {
        #[serde(rename = "document")]
        Document(&'r ast::owned::Document),
    }
    let root = Root::Document(doc);
    canonical_json::to_string(&root)
        .or_else(|_| serde_json::to_value(&root).map(|v| tree_number::to_string(&v)))
        .unwrap_or_default()
}

/// The value [`to_json`] writes, without the text round trip.
fn tree_value(doc: &ast::Document<'_>) -> serde_json::Value {
    serde_json::to_value(Root::Document(doc)).unwrap_or_default()
}

/// The value an export walks: [`tree_value`] with each `pos` cut to its offsets.
pub(crate) fn export_tree_value(
    doc: &ast::Document<'_>,
) -> Result<serde_json::Value, serde_json::Error> {
    export::value::to_value(&Root::Document(doc))
}

#[derive(serde::Serialize)]
#[serde(tag = "type")]
enum Root<'r, 'a> {
    #[serde(rename = "document")]
    Document(&'r ast::Document<'a>),
}

#[cfg(test)]
mod source_limit_tests {
    #[test]
    fn source_larger_than_u32_positions_is_refused() {
        assert!(super::check_source_length(u32::MAX as usize).is_ok());
        if let Some(too_long) = (u32::MAX as usize).checked_add(1) {
            assert_eq!(
                super::check_source_length(too_long),
                Err(super::RenderError::TooLong {
                    profile: "source",
                    limit: u32::MAX as usize,
                })
            );
        }
    }
}
