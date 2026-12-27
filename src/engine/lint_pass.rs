//! The lint's parse passes, and the parse product a prepared lint keeps from
//! the one that gave the lint's parse record (carve-rs#5497).

use super::{Arena, RenderOptions, parse_diagnostics, prepare, stamped_value};
use crate::parse_paths::duplicates::Duplicates;
use crate::{ast, diagnostic, owned_str, resolve, tree_number, view};

/// The parse product of one pass, kept beyond its arena: the owned tree, the
/// JSON where it differs from the tree's own encoding, the expanded include
/// sources and the parse record. A prepared lint keeps the pass its lint ran
/// (carve-rs#5497).
#[derive(Debug)]
pub(crate) struct Kept {
    pub(crate) claims: Vec<crate::api::Entry>,
    pub(crate) json: Option<String>,
    pub(crate) document: ast::owned::Document,
    pub(crate) sources: std::collections::HashMap<String, String>,
    pub(crate) diagnostics: Vec<diagnostic::Diagnostic>,
}

impl Kept {
    pub(super) fn of(
        input: &str,
        doc: &ast::Document<'_>,
        files: Option<&resolve::files::Files<'_>>,
        diagnostics: Vec<diagnostic::Diagnostic>,
    ) -> Option<Self> {
        let sources = files.map_or_else(std::collections::HashMap::new, |f| {
            f.sources()
                .map(|(id, text)| (id.to_string(), text.to_string()))
                .collect()
        });
        // Without an expanded include there is no file to stamp.
        if files.is_none() {
            return Some(Self {
                claims: Vec::new(),
                json: None,
                document: doc.owned_with(&owned_str::Texts::of(input)),
                sources,
                diagnostics,
            });
        }
        let mut v = stamped_value(doc);
        let json = tree_number::to_string(&v);
        if let Some(m) = v.as_object_mut() {
            m.remove("type");
        }
        // The JSON keeps file stamps for the claim pass; the owned tree keeps the
        // resolved structure for rendering.
        let document = crate::ast::owned::document_from_value(v).ok()?;
        Some(Self {
            claims: Vec::new(),
            json: Some(json),
            document,
            sources,
            diagnostics,
        })
    }
}

/// Where a lint call leaves the [`Kept`] product of the pass that gave its
/// parse record. `expanded` marks a pass under a resolver that met no `{{`,
/// which lint parses without the resolver.
pub(crate) struct Keep<'k> {
    pub(crate) kept: &'k mut Option<Kept>,
    pub(crate) expanded: bool,
}

impl<'k> Keep<'k> {
    /// The keep of an optional slot.
    pub(crate) fn of_slot(slot: &'k mut Option<&mut Option<Kept>>, expanded: bool) -> Option<Self> {
        slot.as_deref_mut().map(|kept| Self { kept, expanded })
    }

    fn store(
        &mut self,
        input: &str,
        doc: &mut ast::Document<'_>,
        files: Option<&resolve::files::Files<'_>>,
        diagnostics: &[diagnostic::Diagnostic],
        claims: Vec<crate::api::Entry>,
    ) {
        let stages = doc.stages;
        if self.expanded {
            doc.stages = Some(&resolve::STAGES_EXPANDED);
        }
        *self.kept = Kept::of(input, doc, files, diagnostics.to_vec());
        if let Some(kept) = self.kept { kept.claims = claims; }
        doc.stages = stages;
    }
}

/// Hand the parsed document to `f` as a lint view.
#[cfg(any(test, feature = "fs"))]
pub(crate) fn with_lint_tree<R>(
    input: &str,
    tree_opts: &RenderOptions,
    opts: &RenderOptions,
    same: bool,
    f: impl for<'t> FnOnce(Option<view::V<'t>>, &'t Arena) -> R,
) -> (R, Vec<diagnostic::Diagnostic>) {
    with_lint_tree_keeping(input, tree_opts, opts, same, None, &[], |tree, arena, _| f(tree, arena))
}

/// Lint the entry tree and leave the pass of the returned diagnostics in `keep`.
pub(crate) fn with_lint_tree_keeping<R>(
    input: &str,
    tree_opts: &RenderOptions,
    opts: &RenderOptions,
    same: bool,
    mut keep: Option<Keep<'_>>,
    extensions: &[crate::api::LintExtension],
    f: impl for<'t> FnOnce(Option<view::V<'t>>, &'t Arena, Option<&'t ast::Document<'t>>) -> R,
) -> (R, Vec<diagnostic::Diagnostic>) {
    let arena = Arena::for_input(input);
    let mut diagnostics = Vec::new();
    let prepared = prepare(input, tree_opts, &arena, &mut diagnostics);
    let result = match prepared {
        Ok((doc, _, files)) => {
            let mut claims = Vec::new();
            let claimed = claim_lint(input, tree_opts, extensions, &doc, files.as_ref(), &arena, (&mut diagnostics, &mut claims));
            let (mut doc, original) = match claimed {
                Some(claimed) => (claimed, Some(&*arena.alloc(doc))),
                None => (doc, None),
            };
            if same && let Some(keep) = keep.as_mut() {
                keep.store(input, &mut doc, files.as_ref(), &diagnostics, claims);
            }
            if original.is_some() && files.is_none() {
                resolve::inactive::resolve_inactive(&mut doc, tree_opts, &arena);
            }
            match files {
                None => f(Some(view::V::Doc(arena.alloc(doc))), &arena, original),
                Some(_) => f(Some(view::V::Json(arena.json(stamped_value(&doc)))), &arena, original),
            }
        }
        Err(_) => f(None, &arena, None),
    };
    if !same {
        diagnostics = parse_diagnostics_keeping(input, opts, keep, extensions);
    }
    (result, diagnostics)
}

fn claim_lint<'a>(
    input: &str,
    opts: &RenderOptions,
    extensions: &[crate::api::LintExtension],
    doc: &ast::Document<'a>,
    files: Option<&resolve::files::Files<'_>>,
    arena: &'a Arena,
    (diagnostics, claims): (&mut Vec<diagnostic::Diagnostic>, &mut Vec<crate::api::Entry>),
) -> Option<ast::Document<'a>> {
    if extensions.is_empty() {
        return None;
    }
    let before = Duplicates::reported(doc, diagnostics);
    let claimed = crate::api::Carve::claim_lint_tree(input, opts, extensions, doc, files, arena, claims).ok()??;
    if let Some(before) = before {
        before.in_claimed(&claimed).apply(diagnostics);
    }
    crate::parse_paths::IncludePaths::remap(claimed.children, diagnostics);
    Some(claimed)
}

/// [`parse_diagnostics`] that leaves its pass in `keep`.
fn parse_diagnostics_keeping(
    input: &str,
    opts: &RenderOptions,
    keep: Option<Keep<'_>>,
    extensions: &[crate::api::LintExtension],
) -> Vec<diagnostic::Diagnostic> {
    if keep.is_none() && extensions.is_empty() {
        return parse_diagnostics(input, opts);
    }
    let arena = Arena::for_input(input);
    let mut diagnostics = Vec::new();
    if let Ok((mut doc, _, files)) = prepare(input, opts, &arena, &mut diagnostics) {
        let mut claims = Vec::new();
        doc = claim_lint(input, opts, extensions, &doc, files.as_ref(), &arena, (&mut diagnostics, &mut claims)).unwrap_or(doc);
        if let Some(mut keep) = keep {
            keep.store(input, &mut doc, files.as_ref(), &diagnostics, claims);
        }
    }
    diagnostics
}

/// [`parse_diagnostics`] under `opts`, with the expanded document handed to `f` as a view.
pub(crate) fn with_expanded_tree<R>(
    input: &str,
    opts: &RenderOptions,
    extensions: &[crate::api::LintExtension],
    f: impl for<'t> FnOnce(Option<view::V<'t>>) -> R,
) -> (R, Vec<diagnostic::Diagnostic>) {
    with_expanded_tree_keeping(input, opts, None, extensions, f)
}

/// [`with_expanded_tree`] that leaves its pass in `keep`.
pub(crate) fn with_expanded_tree_keeping<R>(
    input: &str,
    opts: &RenderOptions,
    keep: Option<Keep<'_>>,
    extensions: &[crate::api::LintExtension],
    f: impl for<'t> FnOnce(Option<view::V<'t>>) -> R,
) -> (R, Vec<diagnostic::Diagnostic>) {
    let arena = Arena::for_input(input);
    let mut diagnostics = Vec::new();
    let result = match prepare(input, opts, &arena, &mut diagnostics) {
        Ok((mut doc, _, files)) => {
            let mut claims = Vec::new();
            doc = claim_lint(input, opts, extensions, &doc, files.as_ref(), &arena, (&mut diagnostics, &mut claims)).unwrap_or(doc);
            if let Some(mut keep) = keep {
                keep.store(input, &mut doc, files.as_ref(), &diagnostics, claims);
            }
            f(Some(view::V::Doc(arena.alloc(doc))))
        }
        Err(_) => f(None),
    };
    (result, diagnostics)
}
