//! Stage-specific tree writing, source formatting, HTML rendering, and export.

use super::{
    Arena, Carve, Entry, Error, FormatOptions, Input, Options, Tree, WriteOptions,
    WriteTargetOptions, Written, check_length, extensions, record, refuse_losses,
    render_tree_with_diagnostics, unsupported_as, writer,
};

impl Carve {
    /// `write`: the Carve source of a tree.
    ///
    /// # Errors
    ///
    /// [`Error::Write`] for a writer loss (C2-W-134).
    pub fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<String, Error> {
        refuse_losses(self.write_with_diagnostics(tree, opts)?)
    }

    /// `writeWithDiagnostics`: the Carve source of a tree and the record.
    ///
    /// # Errors
    ///
    /// As [`Carve::write`].
    pub fn write_with_diagnostics(
        &self,
        tree: &Tree,
        opts: &WriteOptions,
    ) -> Result<Written, Error> {
        self.write_to("carve", tree, opts)
            .map_err(|e| unsupported_as(e, "write"))
    }

    /// Writes a tree with the writer of `target`: `html`, `carve`, the
    /// exports `markdown`, `plain` and `ansi`, and the targets registered on
    /// this host.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a target with no writer, naming the known
    /// targets; the writer's error.
    pub fn write_to<'o>(
        &self,
        target: &str,
        tree: &Tree,
        opts: impl Into<WriteTargetOptions<'o>>,
    ) -> Result<Written, Error> {
        let Some(writer) = self.writers.get(target) else {
            return Err(Error::option(
                "target",
                format!(
                    "unknown writer target \"{target}\"; known targets: {}",
                    self.writers.targets().join(", ")
                ),
            ));
        };
        let opts = opts.into();
        if let Some(export_target) = crate::export::Target::from_name(target) {
            return self.write_export(export_target, tree, opts);
        }
        if target == "html" {
            return Self::write_html(tree, opts);
        }
        let WriteTargetOptions::Tree(options) = opts else {
            return Err(Error::option(
                "options",
                format!("the {target} writer needs tree options"),
            ));
        };
        writer.write(tree, &self.with_standard(options))
    }

    fn write_export(
        &self,
        target: crate::export::Target,
        tree: &Tree,
        opts: WriteTargetOptions<'_>,
    ) -> Result<Written, Error> {
        let mut export = match opts {
            WriteTargetOptions::Tree(options) if options.is_default() => {
                crate::export::ExportOptions::from_render(&Options::default())
            }
            WriteTargetOptions::Tree(_) => {
                return Err(Error::option(
                    "options",
                    "export does not read tree writer settings",
                ));
            }
            WriteTargetOptions::Export(options) => options.clone(),
            WriteTargetOptions::Html(_) => {
                return Err(Error::option(
                    "options",
                    "HTML options do not apply to export",
                ));
            }
        };
        export.quote_glyphs.clone_from(&self.host.quotes);
        export.apostrophe.clone_from(&self.host.apostrophe);
        export.roundtrip &= target == crate::export::Target::Markdown;
        crate::export::export_to(target, tree, &export)
    }

    fn write_html(tree: &Tree, opts: WriteTargetOptions<'_>) -> Result<Written, Error> {
        let render = match opts {
            WriteTargetOptions::Tree(options) if options.is_default() => Options::default(),
            WriteTargetOptions::Tree(_) => {
                return Err(Error::option(
                    "options",
                    "HTML does not read tree writer settings",
                ));
            }
            WriteTargetOptions::Html(options) => options.clone(),
            WriteTargetOptions::Export(_) => {
                return Err(Error::option(
                    "options",
                    "export options do not apply to HTML",
                ));
            }
        };
        let rendered = render_tree_with_diagnostics(tree, &render)?;
        Ok(Written {
            output: rendered.html,
            diagnostics: rendered.diagnostics,
        })
    }

    /// `opts` with the standard extensions this host enables, so the writer's
    /// readback claims what this host's parse claims (C2-X-005).
    fn with_standard<'o>(&self, opts: &'o WriteOptions) -> std::borrow::Cow<'o, WriteOptions> {
        let tabs = "carve.tabs";
        if !self.standard.tabs || opts.extensions.iter().any(|e| e == tabs) {
            return std::borrow::Cow::Borrowed(opts);
        }
        let mut owned = opts.clone();
        owned.extensions.push(tabs.into());
        std::borrow::Cow::Owned(owned)
    }

    /// `format`: the canonical Carve source of a source (C2-W-001).
    ///
    /// # Errors
    ///
    /// As [`Carve::write`], and [`Error::Input`] for an input too long.
    pub fn format<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: impl TryInto<FormatOptions, Error = Error>,
    ) -> Result<String, Error> {
        refuse_losses(self.format_with_diagnostics(input, opts)?)
    }

    /// `formatWithDiagnostics`.
    ///
    /// # Errors
    ///
    /// As [`Carve::format`].
    pub fn format_with_diagnostics<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: impl TryInto<FormatOptions, Error = Error>,
    ) -> Result<Written, Error> {
        if self.writers.get("carve").is_none() {
            return Err(Error::Unsupported { call: "format" });
        }
        let (host, opts) = self.prepare_format(opts.try_into()?)?;
        let parse_opts = opts.parse_options();
        let input = input.into();
        let valid = match input {
            Input::Text(_) => true,
            Input::Bytes(b) => std::str::from_utf8(b).is_ok(),
        };
        let settings = crate::write::Settings {
            align_tables: opts.align_tables,
            extensions: opts.extensions.clone(),
            layout: None,
            source: valid.then(|| input.text().to_string()),
            scope: None,
            fallback_source: None,
            text_at: false,
            parsed_source: valid,
        };
        if valid && let Some(written) = format_arena(&host, input, &opts, &parse_opts, &settings)? {
            return Ok(written);
        }
        let parsed = host.parse_claiming(input, &parse_opts)?;
        let doc = parsed.tree.value()?;
        // C2-W-127: `normalize` writes as if there were no sidecar. Positions of a
        // byte input with malformed UTF-8 do not index the replaced text.
        let text = input.text();
        let src = (valid && !opts.normalize).then_some(text.as_ref());
        let (output, written) = crate::write::format_tree(&doc, src, &settings);
        Ok(written_with(parsed.diagnostics, output, written))
    }

    fn prepare_format(&self, mut opts: FormatOptions) -> Result<(Self, FormatOptions), Error> {
        writer::check_extensions(&opts.extensions)?;
        let mut host = self.clone();
        for name in &opts.extensions {
            if !format_has_extension(&host, name) {
                host.enable_standard(name, false)?;
            }
        }
        if self.standard.tabs && !opts.extensions.iter().any(|name| name == "carve.tabs") {
            opts.extensions.push("carve.tabs".into());
        }
        Ok((host, opts))
    }
}

fn format_has_extension(host: &Carve, name: &str) -> bool {
    name == "carve.tab"
        || host.brought.iter().any(|(_, via)| via == name)
        || extensions::standard(name).is_some_and(|bundle| {
            bundle
                .extensions
                .iter()
                .all(|member| host.has_extension(&member.declaration.name))
        })
}

/// `format` of a valid text input on the arena parse, where the owned tree would be the
/// same: no include and no matcher of `host` that could claim a node. `None` otherwise.
fn format_arena(
    host: &Carve,
    input: Input<'_>,
    opts: &FormatOptions,
    parse_opts: &Options,
    settings: &crate::write::Settings,
) -> Result<Option<Written>, Error> {
    if parse_opts.includes.is_some()
        || !host.standard.is_empty()
        || !host.matchers.engine_only()
        || host.extensions.has_transforms()
    {
        return Ok(None);
    }
    check_length(input.len(), parse_opts)?;
    let pool = crate::write::Pool::new();
    let text = input.text();
    let arena = Arena::for_input(&text);
    let mut found = Vec::new();
    let Ok((mut doc, _, None)) = crate::prepare(&text, parse_opts, &arena, &mut found) else {
        return Ok(None);
    };
    let (claims, changed) = host.claim_arena(&mut doc, &arena, &text)?;
    if changed {
        let _ = crate::resolve_tree_unflattened(&mut doc, parse_opts, &arena);
    }
    let doc = crate::view::V::Doc(arena.alloc(doc));
    let src = (!opts.normalize).then_some(text.as_ref());
    let (output, written) = crate::write::format_view(doc, &pool, src, settings);
    let (mut diagnostics, _) = record::cap_includes(&found);
    diagnostics.extend(claims);
    input.remap(&mut diagnostics);
    Ok(Some(written_with(diagnostics, output, written)))
}

/// The result of `format`: the parse record, then the writer's.
fn written_with(parsed: Vec<Entry>, output: String, written: Vec<Entry>) -> Written {
    // C2-N-005: a processor whose output is Carve source expands nothing.
    let mut diagnostics: Vec<Entry> = parsed
        .into_iter()
        .filter(|e| e.code != "include-no-resolver")
        .collect();
    diagnostics.extend(written);
    Written {
        output,
        diagnostics,
    }
}
