//! Stage-specific tree writing, source formatting, HTML rendering, and export.

use crate::parse_paths::duplicates::Duplicates;

use super::{
    Arena, Carve, Entry, Error, FormatOptions, Input, RenderOptions, Tree, WriteOptions,
    WriteResult, WriteTargetOptions, WriterResult, check_length, extensions, record, refuse_losses,
    writer,
};

impl Carve {
    /// Internal JSON and CLI bridge from the wire-format option set.
    pub(crate) fn write_export_flat(
        &self,
        target: crate::export::Target,
        tree: &Tree,
        options: &crate::export::ExportOptions,
    ) -> Result<WriterResult, Error> {
        let mut options = options.clone();
        crate::export::check_write_options(target, &mut options)?;
        match target {
            crate::export::Target::Markdown => self.write_to(
                target.as_str(),
                tree,
                &crate::export::MarkdownExportOptions::from_flat(&options),
            ),
            crate::export::Target::Plain => self.write_to(
                target.as_str(),
                tree,
                &crate::export::PlainTextExportOptions::from_flat(&options),
            ),
            crate::export::Target::Ansi => self.write_to(
                target.as_str(),
                tree,
                &crate::export::AnsiExportOptions::from_flat(&options),
            ),
        }
    }
    /// `write`: the Carve source of a tree.
    ///
    /// # Errors
    ///
    /// [`Error::Layout`] for a supplied layout record the reader refuses
    /// (C2-W-001, C2-L-058); [`Error::Write`] for a writer loss (C2-W-134).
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
    ) -> Result<WriteResult, Error> {
        self.write_to("carve", tree, opts)
            .map(WriterResult::into_write_result)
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
    ) -> Result<WriterResult, Error> {
        let Some(writer) = self.writers.get(target) else {
            return Err(Error::option(
                "target",
                format!(
                    "unknown writer target \"{target}\"; known targets: {}",
                    self.writers.targets().join(", ")
                ),
            ));
        };
        match opts.into() {
            WriteTargetOptions::Tree(options) => writer.write_with(
                tree,
                WriteTargetOptions::Tree(&self.with_standard(tree, options)),
            ),
            WriteTargetOptions::Markdown(options) => {
                let mut options = options.clone();
                self.with_export_quotes(&mut options.common);
                writer.write_with(tree, WriteTargetOptions::Markdown(&options))
            }
            WriteTargetOptions::Plain(options) => {
                let mut options = options.clone();
                self.with_export_quotes(&mut options.common);
                writer.write_with(tree, WriteTargetOptions::Plain(&options))
            }
            WriteTargetOptions::Ansi(options) => {
                let mut options = options.clone();
                self.with_export_quotes(&mut options.common);
                writer.write_with(tree, WriteTargetOptions::Ansi(&options))
            }
            #[cfg(carve_internal)]
            WriteTargetOptions::Export(options) => {
                self.write_export_flat(target.parse()?, tree, options)
            }
            other => writer.write_with(tree, other),
        }
    }

    /// `opts` with the quote glyphs of this host's `carve.smartQuotes` where
    /// the caller supplied none (C2-X-075).
    fn with_export_quotes(&self, opts: &mut crate::export::CommonExportOptions) {
        if opts.quote_glyphs.is_none() {
            opts.quote_glyphs.clone_from(&self.host.quotes);
        }
    }

    /// `opts` with the standard extensions this host enables, so the writer's
    /// readback claims what this host's parse claims (C2-X-005).
    fn with_standard<'o>(
        &self,
        tree: &Tree,
        opts: &'o WriteOptions,
    ) -> std::borrow::Cow<'o, WriteOptions> {
        let mut options = std::borrow::Cow::Borrowed(opts);
        for name in self.matchers.names(extensions::Form::Div) {
            options.to_mut().div_matchers.push(name.to_owned());
        }
        let list = tree.document().extensions.as_deref();
        if !crate::write::lost_declarations::reportable(list).is_empty() {
            options.to_mut().host = Some(std::sync::Arc::new(self.clone()));
        }
        // C2-X-049: the inline matchers matter only for a tree that holds their nodes.
        let declared = |name: &str| {
            let extensions = tree.document().extensions.as_deref();
            extensions.is_some_and(|list| list.iter().any(|e| e.name == name))
        };
        let wiki = self.standard.wiki || self.matchers.claims_inline("wiki");
        let cite = self.standard.cite || self.matchers.claims_inline("cite");
        for (enabled, name) in [
            (self.standard.tabs, super::StandardExtension::Tabs),
            (
                wiki && declared("carve.wiki"),
                super::StandardExtension::Wiki,
            ),
            (
                cite && declared("carve.cite"),
                super::StandardExtension::Cite,
            ),
        ] {
            if enabled && !opts.extensions.iter().any(|e| e.as_str() == name.as_str()) {
                let name = super::WriterExtension::Standard(name);
                options.to_mut().extensions.push(name);
            }
        }
        for name in self.matchers.inline_extensions() {
            if matches!(name, "carve.wiki" | "carve.cite") || !declared(name) {
                continue;
            }
            if let Ok(name) = name.parse::<super::StandardExtension>()
                && !options
                    .extensions
                    .iter()
                    .any(|e| e.as_str() == name.as_str())
            {
                options.to_mut().extensions.push(name.into());
            }
        }
        options
    }

    /// `format`: the canonical Carve source of a source (C2-W-001).
    ///
    /// # Errors
    ///
    /// As [`Carve::write`], and [`Error::Input`] for an input too long.
    pub fn format<'a>(
        &self,
        input: impl Into<Input<'a>>,
        opts: &FormatOptions,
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
        opts: &FormatOptions,
    ) -> Result<WriteResult, Error> {
        if self.writers.get("carve").is_none() {
            return Err(Error::write(
                "carve",
                "no writer is registered for the target carve",
                Vec::new(),
            ));
        }
        let (host, opts) = self.prepare_format(opts.clone())?;
        let parse_opts = opts.parse_options().render_options();
        let input = input.into();
        let valid = match input {
            Input::Text(_) => true,
            Input::Bytes(b) => std::str::from_utf8(b).is_ok(),
        };
        let settings = crate::write::Settings {
            align_tables: opts.align_tables,
            extensions: extensions::claimed_names(
                opts.extensions.iter().map(super::WriterExtension::as_str),
            ),
            div_matchers: host
                .matchers
                .names(extensions::Form::Div)
                .map(str::to_owned)
                .collect(),
            layout: None,
            source: valid.then(|| input.text().to_string()),
            scope: None,
            fallback_source: None,
            text_at: false,
            origin: if valid {
                crate::write::Origin::Format
            } else {
                crate::write::Origin::Supplied
            },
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
        let (output, mut written) = crate::write::format_tree(&doc, src, &settings);
        let output = crate::write::without_live_text(crate::view::V::Json(&doc), output, &written);
        if !valid && let Input::Bytes(bytes) = input {
            crate::write::format_fields::locate(crate::view::V::Json(&doc), bytes, &mut written);
        }
        Ok(written_with(parsed.diagnostics, output, written))
    }

    pub(super) fn prepare_format(
        &self,
        mut opts: FormatOptions,
    ) -> Result<(Self, FormatOptions), Error> {
        writer::check_extensions(&opts.extensions)?;
        let mut host = self.clone();
        for name in &opts.extensions {
            if !format_has_extension(&host, name.as_str())
                && let super::WriterExtension::Standard(standard) = name
            {
                host.enable_standard(*standard, super::StandardOptions::new())?;
            }
        }
        if self.standard.tabs
            && !opts
                .extensions
                .iter()
                .any(|name| name.as_str() == "carve.tabs")
        {
            opts.extensions.push(super::WriterExtension::Standard(
                super::StandardExtension::Tabs,
            ));
        }
        Ok((host, opts))
    }
}

fn format_has_extension(host: &Carve, name: &str) -> bool {
    name == "carve.tab" || host.has_standard(name)
}

impl Carve {
    /// Whether this host claims what the standard extension `name` claims.
    pub(super) fn has_standard(&self, name: &str) -> bool {
        self.brought.iter().any(|(_, via)| via == name)
            || extensions::standard(name).is_some_and(|bundle| {
                bundle
                    .extensions
                    .iter()
                    .all(|member| self.has_extension(&member.declaration.name))
            })
    }
}

/// `format` of a valid text input on the arena parse, where the owned tree would be the
/// same: no include and no matcher of `host` that could claim a node. `None` otherwise.
fn format_arena(
    host: &Carve,
    input: Input<'_>,
    opts: &FormatOptions,
    parse_opts: &RenderOptions,
    settings: &crate::write::Settings,
) -> Result<Option<WriteResult>, Error> {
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
    let before = Duplicates::reported(&doc, &found);
    let (claims, changed) = host.claim_arena(&mut doc, &arena, &text)?;
    if changed {
        let _ = crate::resolve_tree_unflattened(&mut doc, parse_opts, &arena);
        if let Some(before) = before {
            before.in_claimed(&doc).apply(&mut found);
        }
        crate::parse_paths::IncludePaths::remap(doc.children, &mut found);
    }
    let doc = crate::view::V::Doc(arena.alloc(doc));
    let src = (!opts.normalize).then_some(text.as_ref());
    let (output, written) = crate::write::format_view(doc, &pool, src, settings);
    let output = crate::write::without_live_text(doc, output, &written);
    let (mut diagnostics, _) = record::cap_includes(&found);
    diagnostics.extend(claims);
    input.remap(&mut diagnostics);
    Ok(Some(written_with(diagnostics, output, written)))
}

/// The result of `format`: the parse record in source order, then the writer's (C2-W-165).
fn written_with(parsed: Vec<Entry>, source: String, written: Vec<Entry>) -> WriteResult {
    // C2-N-005: a processor whose output is Carve source expands nothing.
    let mut diagnostics: Vec<Entry> = parsed
        .into_iter()
        .filter(|e| e.code != "include-no-resolver")
        .collect();
    crate::entry_order::sort(&mut diagnostics);
    diagnostics.extend(written);
    WriteResult {
        source,
        diagnostics,
    }
}
