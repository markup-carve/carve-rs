//! Expansion for supplied documents and owned views.
use super::{Arena, RenderOptions, ast, diagnostic, snippet, snippet_diagnostics};
use snippet::expand::TreeKind;

/// C2-N-091: expands the snippet uses of a supplied tree in its render arena;
/// each finding names the path of the text that stands in place of its use.
pub(crate) fn expand_tree<'a>(
    doc: &mut ast::Document<'a>,
    opts: &RenderOptions,
    arena: &'a Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
) -> Option<snippet::expand::Guard> {
    expand_for(doc, opts, arena, diags, TreeKind::Supplied)
}

/// The ids that a render of `tree` gives its notes, their marks and its titled blocks.
pub(crate) fn allocated_ids(tree: &ast::owned::Document, opts: &RenderOptions) -> crate::html::Allocated {
    let arena = Arena::new();
    let mut doc = tree.in_arena_deep(&arena);
    let _snippets = expand_tree(&mut doc, opts, &arena, &mut Vec::new());
    let _ = super::resolve_tree(&mut doc, opts, &arena);
    crate::html::allocated_ids(&doc, opts)
}

pub(super) fn expand_for<'a>(
    doc: &mut ast::Document<'a>,
    opts: &RenderOptions,
    arena: &'a Arena,
    diags: &mut Vec<diagnostic::Diagnostic>,
    tree: TreeKind,
) -> Option<snippet::expand::Guard> {
    let mut found = Vec::new();
    let settings = snippet::expand::Settings {
        roundtrip: opts.roundtrip,
        source_len: usize::try_from(doc.src_byte_length.unwrap_or(0)).unwrap_or(0),
        tree,
        origins: false,
        paths: snippet::expand::PathMode::Keep,
    };
    let guard = snippet::expand::expand(doc, arena, settings, &mut found);
    diags.extend(snippet_diagnostics(doc, &found));
    guard
}
