//! Rendering through a [`Carve`] host: transforms on the resolved view and the
//! renderers of each channel (C2-X-052, C2-X-053).

use super::Value;
use super::error::Error;
use super::record::Entry;
use super::{
    Carve, Input, RenderInput, RenderResult, Tree, check_length, early_slots_resolved, extension,
    finish_render, limit, options, record, render, render_tree_with_diagnostics,
    render_with_diagnostics, standard,
};
use crate::options::RenderOptions;
use crate::parse_paths::duplicates::Duplicates;

/// Claims change heading plain text and can invalidate resolved references.
pub(super) fn re_resolve_claimed(tree: &mut Tree, opts: &RenderOptions) -> Result<(), Error> {
    let arena = crate::Arena::new();
    let mut doc = tree.document.take().in_arena_deep(&arena);
    let stages = doc.stages;
    let _ = crate::resolve_tree_unflattened(&mut doc, opts, &arena);
    doc.stages = stages;
    let top = tree.top.take();
    let claimed = doc.extensions.is_some();
    *tree = Tree::from_owned(doc.owned_deep(&arena), top)?;
    if claimed {
        tree.resolved_with(opts.heading_ids);
    }
    Ok(())
}

/// Give document transforms the same written quote glyphs as the HTML renderer.
/// A transform may derive accessible text before the renderer sees the tree.
pub(super) fn render_quote_view(
    mut tree: Tree,
    quotes: &crate::resolve::plain::QuoteGlyphs,
) -> Result<Tree, Error> {
    fn visit(value: &mut Value, quotes: &crate::resolve::plain::QuoteGlyphs, depth: usize) {
        if depth > crate::resolve::VIEW_WALK_CAP {
            return;
        }
        match value {
            Value::Array(items) => {
                for item in items {
                    visit(item, quotes, depth + 1);
                }
            }
            Value::Object(map) => {
                if map.get("type").and_then(Value::as_str) == Some("smart_punctuation") {
                    let kind = map
                        .get("kind")
                        .and_then(Value::as_str)
                        .and_then(crate::ast::SmartPunctuationKind::from_name);
                    let glyph = map.get("glyph").and_then(Value::as_str);
                    if let (Some(kind), Some(glyph)) = (kind, glyph) {
                        let written = crate::resolve::plain::quote_glyph(kind, glyph, Some(quotes));
                        if written != glyph {
                            map.insert("glyph".into(), Value::String(written.to_string()));
                        }
                    }
                }
                for child in map.values_mut() {
                    visit(child, quotes, depth + 1);
                }
            }
            _ => {}
        }
    }
    let mut value = tree.value()?;
    visit(&mut value, quotes, 0);
    let mut view = Tree::trusted_view(value, tree.top.take())?;
    view.sources = std::mem::take(&mut tree.sources);
    Ok(view)
}

pub(super) fn claim_opener(
    sources: &std::collections::HashMap<String, String>,
    input: Input<'_>,
    file: Option<&str>,
    at: usize,
) -> Option<String> {
    match file {
        Some(id) => sources
            .get(id)
            .and_then(|source| standard::opener_name(source, at)),
        None => match input {
            Input::Text(s) => standard::opener_name(s, at),
            Input::Bytes(b) => {
                let line = b
                    .get(at..)?
                    .split(|&c| c == b'\n')
                    .map(String::from_utf8_lossy)
                    .find(|l| !standard::is_attribute_line(l))?;
                standard::opener_name(&line, 0)
            }
        },
    }
}

impl Carve {
    pub(super) fn has_document_transforms(&self) -> bool {
        !self.diff_transformed_view && self.extensions.has_transforms()
    }
    /// `render` with the registered extensions: the source is parsed, the
    /// document transforms run on the resolved view (C2-X-053), and the view
    /// is rendered with the renderers of the channel of `opts.mode`
    /// (C2-X-052). With no extension registered it is [`render`].
    ///
    /// # Errors
    ///
    /// As [`render`].
    pub fn render<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &RenderOptions,
    ) -> Result<String, Error> {
        if self.plain() {
            return render(input, opts);
        }
        Ok(self
            .render_with_diagnostics_for(input.into(), opts, true)?
            .html)
    }

    /// `renderWithDiagnostics` with the registered extensions.
    ///
    /// # Errors
    ///
    /// As [`render_with_diagnostics`].
    pub fn render_with_diagnostics<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &RenderOptions,
    ) -> Result<RenderResult, Error> {
        self.render_with_diagnostics_for(input.into(), opts, false)
    }

    fn render_with_diagnostics_for(
        &self,
        input: Input<'_>,
        opts: &RenderOptions,
        refuse_loss: bool,
    ) -> Result<RenderResult, Error> {
        if self.plain() {
            return render_with_diagnostics(input, opts);
        }
        crate::resolve::view::with_renderers(
            self.extensions.rendered_in(opts, self.standard),
            || {
                crate::resolve::plain::with_text_typography(
                    opts.smart_typography,
                    self.text_quotes(opts),
                    || self.render_extended(input, opts, refuse_loss),
                )
            },
        )
    }

    /// C2-X-075: the quote glyphs the plain text of a render writes, only while smart typography is on.
    pub(super) fn text_quotes(
        &self,
        opts: &RenderOptions,
    ) -> Option<&crate::resolve::plain::QuoteGlyphs> {
        opts.smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten()
    }

    fn render_extended(
        &self,
        input: Input<'_>,
        opts: &RenderOptions,
        refuse_loss: bool,
    ) -> Result<RenderResult, Error> {
        options::validate_render_options(opts)?;
        check_length(input.len(), opts)?;
        if let Some(text) = self.arena_render_text(input, opts)
            && let Some(rendered) = self.render_text(
                text,
                opts,
                refuse_loss,
                matches!(input, Input::Text(_)) && opts.includes.is_none(),
            )
        {
            return rendered;
        }
        let source = Some(input.bytes());
        if refuse_loss {
            let tree = self.parse_tree_claiming(input, opts)?;
            return self.render_deep(tree, opts, true, source);
        }
        let parsed = self.parse_claiming(input, opts)?;
        let mut rendered = self.render_deep(parsed.tree, opts, false, source)?;
        let mut diagnostics = parsed.diagnostics;
        diagnostics.append(&mut rendered.diagnostics);
        rendered.diagnostics = diagnostics;
        rendered.suppressed_diagnostics += parsed.suppressed_diagnostics;
        Ok(rendered)
    }

    /// Valid source that can render without materializing the owned tree.
    fn arena_render_text<'a>(&self, input: Input<'a>, opts: &RenderOptions) -> Option<&'a str> {
        let text = match input {
            Input::Text(text) => Some(text),
            Input::Bytes(bytes) => std::str::from_utf8(bytes).ok(),
        }?;
        (self.standard.is_empty()
            && (opts.includes.is_none() || !text.contains("{{"))
            && (!self.has_document_transforms() || self.extensions.owned_transforms_only())
            && (self.host.quotes.is_none()
                || !opts.smart_typography
                || !self.has_document_transforms()))
        .then_some(text)
    }

    /// The claims of the host's matchers on a tree of the top file in `arena`;
    /// true in the second place when a claim changed the tree.
    pub(super) fn claim_arena<'a>(
        &self,
        doc: &mut crate::ast::Document<'a>,
        arena: &'a crate::Arena,
        text: &str,
    ) -> Result<(Vec<Entry>, bool), Error> {
        if self.claims_nothing() {
            return Ok((Vec::new(), false));
        }
        // Without includes every node is of the top file.
        let opener = |file: Option<&str>, at: usize| {
            file.is_none()
                .then(|| standard::opener_name(text, at))
                .flatten()
        };
        self.matchers.apply_arena(doc, arena, &opener, &|name| {
            self.extensions.declaration(name)
        })
    }

    /// The render of a source in one arena: parse, claims, transforms and
    /// render, with no owned or JSON copy of the whole tree (carve-rs#4366).
    /// `None` when the parse refuses the source, which the general path reports,
    /// and for snippet uses beside document transforms or with `roundtrip`, which it renders.
    fn render_text(
        &self,
        text: &str,
        opts: &RenderOptions,
        refuse_loss: bool,
        claim_before_resolve: bool,
    ) -> Option<Result<RenderResult, Error>> {
        // C2-N-091: a claim or a transform copies the nodes of an expanded use; the general path keeps their carriers.
        if (self.has_document_transforms() || opts.roundtrip) && text.contains("{{") {
            return None;
        }
        let arena = crate::Arena::for_input(text);
        let mut found = Vec::new();
        let mut expanded = Vec::new();
        let mut snippets = None;
        let mut claimed: Result<(Vec<Entry>, bool), Error> = Ok((Vec::new(), false));
        // C2-X-005: engine claimers read no resolution result, so they run on
        // the core parse and one resolve of the claimed tree gives what
        // resolving it again after the claims gave; so does a transform that
        // reads none. A host claimer sees the resolved tree, as in `parse`.
        let early_claims = self.matchers.engine_only() && claim_before_resolve;
        let early = early_claims && self.extensions.parsed_arena_transforms_only();
        let mut early_shift_override = None;
        let prepared = crate::prepare_expanding(
            text,
            opts,
            &arena,
            (!refuse_loss).then_some(&mut found),
            &mut |doc| {
                if early_claims {
                    claimed = self.claim_arena(doc, &arena, text);
                    let shifted = crate::heading_shift::apply(doc.children, opts.heading_shift);
                    early_shift_override = crate::heading_shift::shifted_fact(
                        shifted,
                        opts.heading_shift,
                        self.has_document_transforms(),
                    );
                }
                if early && claimed.is_ok() {
                    self.extensions.transform_parsed_arena(doc, &arena);
                }
            },
            Some((
                &mut expanded,
                &mut snippets,
                crate::snippet::expand::PathMode::Keep,
            )),
        );
        found.extend(
            expanded
                .iter()
                .map(crate::snippet::expand::Finding::diagnostic),
        );
        let (mut doc, _, _) = prepared.ok()?;
        let mut late_shift_override = None;
        if !early_claims {
            let before = Duplicates::reported(&doc, &found);
            claimed = self.claim_arena(&mut doc, &arena, text);
            if let Some(before) = before {
                before.in_claimed(&doc).apply(&mut found);
            }
            let shifted = crate::heading_shift::apply(doc.children, opts.heading_shift);
            late_shift_override = crate::heading_shift::shifted_fact(
                shifted,
                opts.heading_shift,
                self.has_document_transforms(),
            );
        }
        early_slots_resolved(early_claims, claimed.as_ref(), &doc)?;
        let shift_override = early_shift_override.or(late_shift_override);
        crate::parse_paths::IncludePaths::remap(doc.children, &mut found);
        let (mut diagnostics, suppressed) = record::cap_includes(&found);
        let changed = match claimed {
            Ok((entries, changed)) => {
                diagnostics.extend(entries);
                changed && !early_claims
            }
            Err(e) => return Some(Err(e)),
        };
        let (doc, files) = self.resolve_claimed(doc, &arena, opts, early, changed);
        Some(
            self.render_arena(
                &doc,
                files.as_ref(),
                opts,
                Vec::new(),
                refuse_loss,
                RenderInput {
                    arena: &arena,
                    shift_override: shift_override.as_ref(),
                    source: Some(text.as_bytes()),
                },
            )
            .map(|mut rendered| {
                diagnostics.append(&mut rendered.diagnostics);
                rendered.diagnostics = diagnostics;
                rendered.suppressed_diagnostics += suppressed;
                rendered
            }),
        )
    }

    /// The one-arena render's tree after its claims: transformed and resolved
    /// again where a transform or a late claim changed it.
    fn resolve_claimed<'a>(
        &self,
        mut doc: crate::ast::Document<'a>,
        arena: &'a crate::Arena,
        opts: &RenderOptions,
        early: bool,
        changed: bool,
    ) -> (
        crate::ast::Document<'a>,
        Option<crate::resolve::files::Files<'a>>,
    ) {
        if early {
            (doc, None)
        } else if self.has_document_transforms() {
            // C2-X-053: a transform sees the resolved view, which is resolved again after it.
            if changed {
                let _ = crate::resolve_tree_unflattened(&mut doc, opts, arena);
            }
            let mut owned = doc.owned_deep(arena);
            self.extensions.transform_owned(&mut owned);
            let mut doc = owned.in_arena_deep(arena);
            let files = crate::resolve_tree(&mut doc, opts, arena);
            (doc, files)
        } else if changed {
            let files = crate::resolve_tree(&mut doc, opts, arena);
            (doc, files)
        } else {
            (doc, None)
        }
    }

    /// `render` of a supplied tree with the registered extensions.
    ///
    /// # Errors
    ///
    /// As [`render_tree`](super::render_tree).
    pub fn render_tree(&self, tree: &Tree, opts: &RenderOptions) -> Result<String, Error> {
        options::validate_render_options(opts)?;
        if self.plain() {
            let rendered = tree
                .on_its_stack(|| Ok(crate::render_tree_with_diagnostics(tree.document(), opts)?))?;
            return Ok(finish_render(rendered, opts, true)?.html);
        }
        Ok(self.render_deep(tree.clone(), opts, true, None)?.html)
    }

    /// `renderWithDiagnostics` of a supplied tree with the registered extensions.
    ///
    /// # Errors
    ///
    /// As [`render_tree`](super::render_tree).
    pub fn render_tree_with_diagnostics(
        &self,
        tree: &Tree,
        opts: &RenderOptions,
    ) -> Result<RenderResult, Error> {
        if self.plain() {
            return render_tree_with_diagnostics(tree, opts);
        }
        self.render_deep(tree.clone(), opts, false, None)
    }

    pub(crate) fn render_pipeline(
        &self,
        tree: Tree,
        opts: &RenderOptions,
        refuse_loss: bool,
        source: Option<&[u8]>,
    ) -> Result<RenderResult, Error> {
        options::validate_render_options(opts)?;
        crate::resolve::view::with_renderers(
            self.extensions.rendered_in(opts, self.standard),
            || {
                crate::resolve::plain::with_text_typography(
                    opts.smart_typography,
                    self.text_quotes(opts),
                    || self.render_view_quoted(tree, opts, refuse_loss, source),
                )
            },
        )
    }

    /// The resolved view the registered transforms return for `tree`, `None` without a transform.
    pub(super) fn transformed_view(
        &self,
        tree: &Tree,
        opts: &RenderOptions,
    ) -> Result<Option<Tree>, Error> {
        if !self.has_document_transforms() {
            return Ok(None);
        }
        let run = || -> Result<Tree, Error> {
            let mut tree = Tree::lazy_view(tree.document().clone(), tree.top.clone());
            if opts.heading_shift != 0 {
                tree.document.with_mut(|doc| {
                    crate::heading_shift::apply_owned(&mut doc.children, opts.heading_shift);
                });
                tree.json = std::sync::OnceLock::new();
            }
            if opts.smart_typography
                && let Some(quotes) = self.quote_glyphs.as_ref()
            {
                tree = render_quote_view(tree, quotes)?;
            }
            let (mut resolved, _, mut kept) =
                crate::resolved_owned_expanded(tree.document(), opts, &mut Vec::new());
            let positions = crate::resolve::fragment::take_internal_positions(&mut resolved);
            if self.has_document_transforms() && self.extensions.owned_transforms_only() {
                crate::snippet::expand::transforming(&mut kept, || {
                    self.extensions.transform_owned(&mut resolved);
                });
                crate::resolve::fragment::restore_internal_positions(&mut resolved, &positions);
                kept.mend(&mut resolved);
                return Ok(Tree::lazy_view(resolved, tree.top.clone()));
            }
            let view = Tree::lazy_view(resolved, tree.top.clone());
            let apply = || self.extensions.transform(view, opts);
            let mut view = crate::snippet::expand::transforming(&mut kept, apply).0;
            view.document.with_mut(|doc| {
                crate::resolve::fragment::restore_internal_positions(doc, &positions);
                kept.mend(doc);
            });
            view.json = std::sync::OnceLock::new();
            Ok(view)
        };
        Ok(Some(crate::resolve::view::with_renderers(
            self.extensions.rendered_in(opts, self.standard),
            || {
                crate::resolve::plain::with_text_typography(
                    opts.smart_typography,
                    self.text_quotes(opts),
                    run,
                )
            },
        )?))
    }

    fn render_view_quoted(
        &self,
        tree: Tree,
        opts: &RenderOptions,
        refuse_loss: bool,
        source: Option<&[u8]>,
    ) -> Result<RenderResult, Error> {
        let mut tree = tree;
        let sources = std::mem::take(&mut tree.sources);
        let mut shifted = None;
        if opts.heading_shift != 0 {
            // C2-H-208: the shift comes before the first document transform.
            shifted = tree.document.with_mut(|d| {
                crate::heading_shift::apply_owned(&mut d.children, opts.heading_shift)
            });
            tree.json = std::sync::OnceLock::new();
            tree.canonical = true;
        }
        if opts.smart_typography
            && self.has_document_transforms()
            && let Some(quotes) = self.quote_glyphs.as_ref()
        {
            tree = render_quote_view(tree, quotes)?;
        }
        let shift_override = crate::heading_shift::shifted_fact(
            shifted,
            opts.heading_shift,
            self.has_document_transforms(),
        );
        // C2-X-053: transforms see the resolved view; without one the render resolves the tree itself.
        // C2-N-091: the view they receive is expanded; the findings of the expansion stand for it.
        let mut snippets = Vec::new();
        let mut authored = None;
        let mut kept = crate::snippet::expand::Kept::default();
        let (view, mut transform_entries) =
            if self.has_document_transforms() && self.extensions.owned_transforms_only() {
                let (mut resolved, marks, carried) =
                    crate::resolved_owned_expanded(tree.document(), opts, &mut snippets);
                authored = Some(marks);
                kept = carried;
                let positions = crate::resolve::fragment::take_internal_positions(&mut resolved);
                crate::snippet::expand::transforming(&mut kept, || {
                    self.extensions.transform_owned(&mut resolved);
                });
                crate::resolve::fragment::restore_internal_positions(&mut resolved, &positions);
                kept.mend(&mut resolved);
                (Tree::render_view(resolved, tree.top), Vec::new())
            } else if self.has_document_transforms() {
                let (mut resolved, marks, carried) =
                    crate::resolved_owned_expanded(tree.document(), opts, &mut snippets);
                authored = Some(marks);
                kept = carried;
                let positions = crate::resolve::fragment::take_internal_positions(&mut resolved);
                let view = Tree::lazy_view(resolved, tree.top);
                let apply = || self.extensions.transform(view, opts);
                let (mut view, entries) = crate::snippet::expand::transforming(&mut kept, apply);
                view.document.with_mut(|doc| {
                    crate::resolve::fragment::restore_internal_positions(doc, &positions);
                    kept.mend(doc);
                });
                view.json = std::sync::OnceLock::new();
                (view, entries)
            } else {
                (tree, Vec::new())
            };
        let arena = crate::Arena::new();
        let mut doc = view.document().in_arena_deep(&arena);
        let _guard = match &authored {
            // C2-N-095: a view a transform returned is not expanded.
            Some(marks) => {
                let found = crate::snippet::expand::refuse_transformed(&mut doc, &arena, marks);
                snippets.extend(crate::snippet_diagnostics(&doc, &found));
                // C2-H-215: the nodes a transform kept still carry their snippet carriers.
                crate::snippet::expand::restore(doc.children, kept)
            }
            None => {
                let guard = crate::expand_tree(&mut doc, opts, &arena, &mut snippets);
                // A renderer gets the nodes of an extension without their addresses.
                if crate::snippet::expand::with_side(|side| {
                    side.is_some_and(|side| side.extensions)
                }) {
                    super::extensions::name_snippets(&mut doc, &arena);
                }
                guard
            }
        };
        if !snippets.is_empty() {
            let (mut entries, _) = record::cap_includes(&snippets);
            entries.append(&mut transform_entries);
            transform_entries = entries;
        }
        let files = crate::resolve::fragment::resolve_for_render(&mut doc, opts, &arena, &sources);
        self.render_arena(
            &doc,
            files.as_ref(),
            opts,
            transform_entries,
            refuse_loss,
            RenderInput {
                arena: &arena,
                shift_override: shift_override.as_ref(),
                source,
            },
        )
    }

    /// Renders a tree in an arena that [`crate::resolve_tree`] resolved with
    /// the registered renderers, and finishes the record.
    fn render_arena<'a>(
        &self,
        doc: &crate::ast::Document<'a>,
        files: Option<&crate::resolve::files::Files<'a>>,
        opts: &RenderOptions,
        transform_entries: Vec<Entry>,
        refuse_loss: bool,
        input: RenderInput<'_>,
    ) -> Result<RenderResult, Error> {
        let used_ids = || standard::UsedIds::of_arena(doc);
        let host = extension::Host::new(
            &self.extensions,
            self.standard,
            &self.host,
            opts,
            &used_ids,
            doc.extensions,
            self.diff_inert_renderer,
        );
        let rendered = crate::render_arena_hooked(
            doc,
            input.arena,
            opts,
            files,
            &host,
            input.shift_override,
            input.source,
        );
        let (entries, suppressed) = record::cap_includes(&rendered.diagnostics);
        let mut diagnostics = transform_entries;
        diagnostics.extend(entries);
        let (dropped, lost) = limit(
            opts,
            &mut diagnostics,
            &rendered.dropped_losses,
            refuse_loss,
        )?;
        Ok(RenderResult {
            html: if opts.strict_losses && lost {
                String::new()
            } else {
                rendered.html
            },
            diagnostics,
            suppressed_diagnostics: suppressed + dropped,
        })
    }
}
