//! The writer registry: one interface for every output format that writes a
//! resolved 0.2 tree (C2-W-001). HTML and Carve are built in, and so are the
//! exports of [`crate::export`] under the reserved targets `markdown`,
//! `plain` and `ansi`.

use super::{Entry, Error, RenderOptions, Tree};
use crate::options::HeadingIds;
use crate::write::empty_bodies::{EmptyBodies, with_filled_bodies};
use crate::write::line_block_comments::{LineBlockComments, without_line_comments};
use crate::write::{UnwrappedBlocks, may_unwrap, refused_paths, without_marks};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

#[path = "code_value_repair.rs"]
mod code_value_repair;
#[path = "writer_extension_list.rs"]
mod extension_list;
pub(crate) use extension_list::Host as WritingHost;

/// The options of a supplied-tree writer.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct WriteOptions {
    /// Align table columns in the written source.
    pub align_tables: bool,
    pub(crate) div_matchers: Vec<String>,
    /// The host that writes, for a tree with an extension list (C2-W-167).
    pub(crate) host: Option<extension_list::Host>,
    /// The standard and child extensions the Carve writer enables.
    pub extensions: Vec<super::WriterExtension>,
    /// The sidecar returned with the tree (C2-L-004). The Carve writer reads
    /// its spellings (C2-W-083).
    pub layout: Option<super::SourceLayout>,
}

impl WriteOptions {
    /// Sets standard bundles and writer child extensions by their variants.
    #[must_use]
    pub fn with_writer_extensions(
        mut self,
        names: impl IntoIterator<Item = super::WriterExtension>,
    ) -> Self {
        self.extensions = names.into_iter().collect();
        self
    }

    /// Returns the configured writer extension variants.
    ///
    /// # Errors
    /// This typed collection cannot contain an invalid extension name.
    pub fn writer_extensions(&self) -> Result<Vec<super::WriterExtension>, Error> {
        Ok(self.extensions.clone())
    }

    pub(crate) fn is_default(&self) -> bool {
        !self.align_tables && self.extensions.is_empty() && self.layout.is_none()
    }
}

/// Settings accepted by source formatting (C2-H-137). Render-only settings
/// cannot be supplied to this stage.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct FormatOptions {
    /// Align table columns in canonical source.
    pub align_tables: bool,
    /// Ignore authored layout while formatting.
    pub normalize: bool,
    /// Standard and child extensions enabled while parsing and formatting.
    pub extensions: Vec<super::WriterExtension>,
    /// Heading identifier policy used during resolution.
    pub heading_ids: HeadingIds,
    /// Refused when set: a format call expands no include (C2-N-005). Pass a
    /// resolver to `parse_with_diagnostics` or `lint` to find a missing file.
    pub includes: Option<crate::include::Includes>,
}

impl FormatOptions {
    /// Sets standard bundles and formatter child extensions by their variants.
    #[must_use]
    pub fn with_writer_extensions(
        mut self,
        names: impl IntoIterator<Item = super::WriterExtension>,
    ) -> Self {
        self.extensions = names.into_iter().collect();
        self
    }

    /// Returns the configured formatter extension variants.
    ///
    /// # Errors
    /// This typed collection cannot contain an invalid extension name.
    pub fn writer_extensions(&self) -> Result<Vec<super::WriterExtension>, Error> {
        Ok(self.extensions.clone())
    }

    pub(crate) fn parse_options(&self) -> crate::options::ParseOptions {
        crate::options::ParseOptions {
            heading_ids: self.heading_ids,
            ..crate::options::ParseOptions::default()
        }
    }
}

/// Stage-specific settings for a named writer target.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum WriteTargetOptions<'a> {
    /// Settings for the Carve tree writer and host-registered writers.
    Tree(&'a WriteOptions),
    /// Settings for HTML rendering.
    Html(&'a RenderOptions),
    /// Settings for Markdown export.
    Markdown(&'a crate::export::MarkdownExportOptions),
    /// Settings for plain-text export.
    Plain(&'a crate::export::PlainTextExportOptions),
    /// Settings for ANSI export.
    Ansi(&'a crate::export::AnsiExportOptions),
    /// Internal test compatibility for 0.2.0 option assertions.
    #[cfg(carve_internal)]
    #[doc(hidden)]
    Export(&'a crate::export::ExportOptions),
}

impl<'a> From<&'a WriteOptions> for WriteTargetOptions<'a> {
    fn from(options: &'a WriteOptions) -> Self {
        Self::Tree(options)
    }
}

impl<'a> From<&'a RenderOptions> for WriteTargetOptions<'a> {
    fn from(options: &'a RenderOptions) -> Self {
        Self::Html(options)
    }
}

impl<'a> From<&'a crate::export::MarkdownExportOptions> for WriteTargetOptions<'a> {
    fn from(options: &'a crate::export::MarkdownExportOptions) -> Self {
        Self::Markdown(options)
    }
}
impl<'a> From<&'a crate::export::PlainTextExportOptions> for WriteTargetOptions<'a> {
    fn from(options: &'a crate::export::PlainTextExportOptions) -> Self {
        Self::Plain(options)
    }
}
impl<'a> From<&'a crate::export::AnsiExportOptions> for WriteTargetOptions<'a> {
    fn from(options: &'a crate::export::AnsiExportOptions) -> Self {
        Self::Ansi(options)
    }
}
#[cfg(carve_internal)]
impl<'a> From<&'a crate::export::ExportOptions> for WriteTargetOptions<'a> {
    fn from(options: &'a crate::export::ExportOptions) -> Self {
        Self::Export(options)
    }
}

/// The output of a writer and its record (C2-W-134).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct WriterResult {
    /// Losses omitted from the diagnostic list by the target's limit.
    pub suppressed_diagnostics: usize,
    /// The written output.
    pub output: String,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
}

/// The Carve source of `writeWithDiagnostics` and `formatWithDiagnostics`, and
/// the record (C2-W-134).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct WriteResult {
    /// The written Carve source.
    pub source: String,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
}

impl From<super::RenderResult> for WriterResult {
    fn from(rendered: super::RenderResult) -> Self {
        Self {
            output: rendered.html,
            diagnostics: rendered.diagnostics,
            suppressed_diagnostics: rendered.suppressed_diagnostics,
        }
    }
}

impl WriterResult {
    /// The Carve source this writer output holds.
    pub(crate) fn into_write_result(self) -> WriteResult {
        WriteResult {
            source: self.output,
            diagnostics: self.diagnostics,
        }
    }
}

/// A writer of one target format. It refuses with [`Error::Write`] where
/// C2-W-134 makes a loss an error.
pub trait Writer: Send + Sync {
    /// The target name, such as `html`, `carve` or `markdown`.
    fn target(&self) -> &str;

    /// Writes the tree.
    ///
    /// # Errors
    ///
    /// [`Error::Write`] for a refused tree; any error of the calls it uses.
    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error>;

    /// Writes the tree with the options of its stage; [`super::Carve::write_to`]
    /// calls this. The default writes tree options with [`Writer::write`] and
    /// refuses the others.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for options this writer does not read; the errors of [`Writer::write`].
    fn write_with(&self, tree: &Tree, opts: WriteTargetOptions<'_>) -> Result<WriterResult, Error> {
        match opts {
            WriteTargetOptions::Tree(options) => self.write(tree, options),
            _ => Err(Error::option(
                "options",
                format!("the {} writer needs tree options", self.target()),
            )),
        }
    }
}

/// The built-in HTML writer: the render of a supplied tree (C2-A-135).
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct HtmlWriter;

impl Writer for HtmlWriter {
    #[allow(clippy::unnecessary_literal_bound)] // the trait lets other writers borrow
    fn target(&self) -> &str {
        "html"
    }

    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error> {
        if !opts.is_default() {
            return Err(Error::unread_option(
                "options",
                "HTML does not read tree writer settings",
            ));
        }
        self.write_with(tree, WriteTargetOptions::Html(&RenderOptions::default()))
    }

    fn write_with(&self, tree: &Tree, opts: WriteTargetOptions<'_>) -> Result<WriterResult, Error> {
        let render = match opts {
            WriteTargetOptions::Html(options) => options,
            WriteTargetOptions::Tree(_) => {
                return Err(Error::unread_option(
                    "options",
                    "HTML does not read tree writer settings",
                ));
            }
            WriteTargetOptions::Markdown(_)
            | WriteTargetOptions::Plain(_)
            | WriteTargetOptions::Ansi(_) => {
                return Err(Error::option(
                    "options",
                    "export options do not apply to HTML",
                ));
            }
            #[cfg(carve_internal)]
            WriteTargetOptions::Export(_) => {
                return Err(Error::option(
                    "options",
                    "export options do not apply to HTML",
                ));
            }
        };
        let rendered = super::render_tree_with_diagnostics(tree, render)?;
        Ok(rendered.into())
    }
}

/// The built-in Carve writer (`writer.md`): canonical source for a tree, and
/// the losses of C2-W-011 in its record. [`super::Carve::write`] refuses with
/// [`Error::Write`] where that record holds one (C2-W-134).
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct CarveWriter;

impl Writer for CarveWriter {
    #[allow(clippy::unnecessary_literal_bound)] // the trait lets other writers borrow
    fn target(&self) -> &str {
        "carve"
    }

    fn write(&self, tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error> {
        tree.on_its_stack(|| {
            if let Some(layout) = &opts.layout {
                check_extensions(&opts.extensions)?;
                let arena = crate::Arena::new();
                let document = tree.document().in_arena(&arena);
                read_layout(crate::view::V::Doc(&document), layout)?;
            }
            let mut written = Self::write_unwrapped(tree, opts)?;
            written.diagnostics = without_marks(written.diagnostics);
            if extension_list::is_lost(tree, opts, &written) {
                let loss = crate::write::lost_declarations::list_loss();
                written.diagnostics.insert(0, loss);
            }
            Ok(written)
        })
    }
}

impl CarveWriter {
    /// The write of `tree`, in which the blocks in a section or a lost extension are written as outside of it.
    fn write_unwrapped(tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error> {
        let write = |tree: &Tree, opts: &WriteOptions| {
            let first = Self::write_named(tree, opts)?;
            Ok(Self::finish_losses(tree, opts, first))
        };
        if tree.is_core_parse() || !may_unwrap(tree.document()) {
            return write(tree, opts);
        }
        let arena = crate::Arena::new();
        let doc = tree.document().in_arena(&arena);
        let doc = crate::view::V::Doc(&doc);
        let mut refused = HashSet::new();
        let mut blocks = UnwrappedBlocks::of(doc, &refused);
        loop {
            let mut written = if blocks.is_empty() {
                write(tree, opts)?
            } else {
                let mut copy = tree.clone_for_write_repair();
                copy.document.with_mut(|doc| blocks.put_in_document(doc));
                let options = Self::with_moved_layout(opts, |record| blocks.put_in_layout(record));
                write(&copy, &options)?
            };
            written.diagnostics = blocks.with_losses(written.diagnostics);
            // A block extension gives way to its fallback where its source form does not read back.
            refused.extend(refused_paths(&written.diagnostics));
            let known = blocks.len();
            blocks = UnwrappedBlocks::of(doc, &refused);
            if blocks.len() == known {
                return Ok(written);
            }
        }
    }

    /// The write of `tree` where no text reads back as a construct.
    fn write_once(tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error> {
        let mut written = Self::write_named(tree, opts)?;
        if !written.diagnostics.is_empty() {
            let arena = crate::Arena::new();
            let doc = tree.document().in_arena(&arena);
            let doc = crate::view::V::Doc(&doc);
            written.output =
                crate::write::without_live_text(doc, written.output, &written.diagnostics);
        }
        Ok(written)
    }

    /// The write of `tree` with a report for each loss.
    fn write_named(tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error> {
        let first = Self::write_base(tree, opts)?;
        let repaired = Self::repair_code(tree, opts, first);
        Ok(Self::name_independent_losses(tree, opts, repaired))
    }

    /// `written` with what a loss kept from reading back as `tree`: the rows of its tables, its texts and its links,
    /// and with each loss in a caption.
    pub(super) fn finish_losses(
        tree: &Tree,
        opts: &WriteOptions,
        written: WriterResult,
    ) -> WriterResult {
        if written.diagnostics.is_empty() {
            return written;
        }
        let arena = crate::Arena::new();
        let doc = tree.document().in_arena(&arena);
        let doc = crate::view::V::Doc(&doc);
        let finished = Self::finish_links(tree, doc, opts, written);
        let settings = Self::settings(opts);
        let first = (finished.output, finished.diagnostics);
        let first = crate::write::with_lost_sections_and_lines(doc, &settings, first);
        let options = WriteOptions {
            layout: None,
            ..opts.clone()
        };
        let second =
            crate::write::with_lost_captions(tree.document(), doc, &settings, first, |small| {
                let small = Tree::lazy_view(small, None);
                let first = Self::write_named(&small, &options).ok()?;
                let arena = crate::Arena::new();
                let doc = small.document().in_arena(&arena);
                let second = Self::finish_links(&small, crate::view::V::Doc(&doc), &options, first);
                Some((second.output, second.diagnostics))
            });
        let (output, diagnostics) = crate::write::with_lost_caption_ends(doc, second);
        WriterResult {
            output,
            diagnostics,
            ..finished
        }
    }

    /// `written` with the rows of its tables, its texts and its links as in `tree`. `doc` is its view.
    fn finish_links(
        tree: &Tree,
        doc: crate::view::V<'_>,
        opts: &WriteOptions,
        written: WriterResult,
    ) -> WriterResult {
        if written.diagnostics.is_empty() {
            return written;
        }
        let read_arena = std::cell::OnceCell::new();
        let read_back = crate::write::ReadBack::new(&read_arena);
        let finished = Self::finish_texts(tree, doc, opts, written, &read_back);
        let first = (finished.output, finished.diagnostics);
        let (output, diagnostics) =
            crate::write::with_kept_links(doc, first, &read_back, |joined| {
                let mut copy = tree.clone_for_write_repair();
                copy.document.with_mut(|doc| joined.put_in_document(doc));
                let options = Self::with_moved_layout(opts, |record| joined.put_in_layout(record));
                let first = Self::write_named(&copy, &options).ok()?;
                let (arena, read_arena) = (crate::Arena::new(), std::cell::OnceCell::new());
                let doc = copy.document().in_arena(&arena);
                let doc = crate::view::V::Doc(&doc);
                let read_back = crate::write::ReadBack::new(&read_arena);
                let second = Self::finish_texts(&copy, doc, &options, first, &read_back);
                Some((second.output, second.diagnostics))
            });
        let written = (output, diagnostics);
        let (output, diagnostics) = crate::write::with_false_signs(doc, written, &read_back);
        WriterResult {
            output,
            diagnostics,
            ..finished
        }
    }

    /// `opts` with the layout record that `change` moves to a changed tree.
    fn with_moved_layout(
        opts: &WriteOptions,
        change: impl FnOnce(&mut super::LayoutRecord),
    ) -> WriteOptions {
        let record = opts.layout.as_ref().and_then(super::SourceLayout::record);
        let layout = record.and_then(|record| {
            let mut record = record.clone();
            change(&mut record);
            super::SourceLayout::from_record(record).ok()
        });
        WriteOptions {
            layout,
            ..opts.clone()
        }
    }

    /// `written` with the rows of its tables and its texts as in `tree`. `doc` is its view.
    fn finish_texts(
        tree: &Tree,
        doc: crate::view::V<'_>,
        opts: &WriteOptions,
        written: WriterResult,
        read_back: &crate::write::ReadBack<'_>,
    ) -> WriterResult {
        if written.diagnostics.is_empty() {
            return written;
        }
        let first = (written.output, written.diagnostics);
        let settings = Self::settings(opts);
        let (output, diagnostics) =
            crate::write::finish_losses(doc, &settings, first, read_back, |escaped| {
                let mut copy = tree.clone_for_write_repair();
                copy.document.with_mut(|doc| escaped.put_in_document(doc));
                let options = Self::with_moved_layout(opts, |record| escaped.put_in_layout(record));
                let second = Self::write_once(&copy, &options).ok()?;
                Some((second.output, second.diagnostics))
            });
        WriterResult {
            output,
            diagnostics,
            ..written
        }
    }

    /// C2-W-124: `written` with the losses beside a verbatim span that no source holds at their own places.
    fn name_independent_losses(
        tree: &Tree,
        opts: &WriteOptions,
        mut written: WriterResult,
    ) -> WriterResult {
        use crate::write::independent_losses::{Written, merge, replace_spans};
        if !written
            .diagnostics
            .iter()
            .any(|entry| entry.code == "structure-unspellable")
        {
            return written;
        }
        let mut plain = tree.clone_for_write_repair();
        let spans = plain.document.with_mut(replace_spans);
        if spans.is_empty() {
            return written;
        }
        let options = WriteOptions {
            layout: None,
            ..opts.clone()
        };
        let Ok(alone) = Self::write_base(&plain, &options) else {
            return written;
        };
        // The repair can change the lines of `written`, so the control takes it too.
        let alone = Self::repair_code(&plain, &options, alone);
        let arena = crate::Arena::new();
        let original = tree.document().in_arena(&arena);
        let document = plain.document().in_arena(&arena);
        written.diagnostics = merge(
            crate::view::V::Doc(&original),
            crate::view::V::Doc(&document),
            &spans,
            Written {
                source: &written.output,
                losses: written.diagnostics,
            },
            Written {
                source: &alone.output,
                losses: alone.diagnostics,
            },
        );
        written
    }

    pub(super) fn repair_code(
        tree: &Tree,
        opts: &WriteOptions,
        first: WriterResult,
    ) -> WriterResult {
        if first.diagnostics.is_empty() || crate::write::loses_only_cell_blocks(&first.diagnostics)
        {
            return first;
        }
        let scope = crate::write::SourceScope::new(
            tree.document()
                .children
                .iter()
                .filter_map(crate::write::Definition::of_owned),
        );
        let readback = crate::write::CodeReadback::new(
            scope,
            opts.extensions.iter().map(ToString::to_string).collect(),
        );
        code_value_repair::repair(
            tree,
            first,
            &readback,
            !tree.is_core_parse() || opts.layout.is_some() || !opts.extensions.is_empty(),
            |candidate| Self::write_base(candidate, opts),
        )
    }

    fn settings(opts: &WriteOptions) -> crate::write::Settings {
        crate::write::Settings {
            align_tables: opts.align_tables,
            extensions: super::extensions::claimed_names(
                opts.extensions.iter().map(super::WriterExtension::as_str),
            ),
            div_matchers: opts.div_matchers.clone(),
            layout: None,
            source: None,
            scope: None,
            fallback_source: None,
            text_at: false,
            origin: crate::write::Origin::Supplied,
        }
        .with_layout(opts.layout.as_ref().map(super::SourceLayout::as_value))
    }

    fn write_base(tree: &Tree, opts: &WriteOptions) -> Result<WriterResult, Error> {
        check_extensions(&opts.extensions)?;
        let settings = Self::settings(opts);
        // A tree from this engine's parse is already normalized. Its typed
        // view needs no JSON wire copy or scan of normalization facts.
        if tree.is_core_parse() && settings.layout.is_none() && opts.extensions.is_empty() {
            let arena = crate::Arena::new();
            let document = tree.document().in_arena(&arena);
            let pool = crate::write::Pool::new();
            let (output, diagnostics) =
                crate::write::write_view(crate::view::V::Doc(&document), &pool, &settings);
            // Each CR that a line ending takes is a loss, so only a tree with one is read for them.
            if diagnostics.is_empty()
                || !crate::write::JsonFacts::of_view(crate::view::V::Doc(&document))
                    .has_empty_bodies(settings.fills_crs())
            {
                return Ok(WriterResult {
                    suppressed_diagnostics: 0,
                    output,
                    diagnostics,
                });
            }
        }
        let (arena, pool) = (crate::Arena::new(), crate::write::Pool::new());
        let document = tree.document().in_arena(&arena);
        let view = crate::view::V::Doc(&document);
        let facts = crate::write::JsonFacts::of_view(view);
        let crs = settings.fills_crs();
        if !facts.may_fill(crs) {
            return Ok(Self::write_hosted(tree, (view, &pool), &settings, facts));
        }
        let (output, diagnostics) =
            with_filled_bodies(view, crs, facts.may_pass_row_limit(), |bodies| {
                let result = match bodies {
                    Some(bodies) => Self::write_filled(tree, bodies, &settings),
                    None => Self::write_hosted(tree, (view, &pool), &settings, facts),
                };
                (result.output, result.diagnostics)
            });
        Ok(WriterResult {
            suppressed_diagnostics: 0,
            output,
            diagnostics,
        })
    }

    fn write_filled(
        tree: &Tree,
        bodies: &EmptyBodies,
        settings: &crate::write::Settings,
    ) -> WriterResult {
        let mut filled = tree.clone_for_write_repair();
        filled.document.with_mut(|document| bodies.fill(document));
        let (arena, pool) = (crate::Arena::new(), crate::write::Pool::new());
        let document = filled.document().in_arena(&arena);
        let view = crate::view::V::Doc(&document);
        let facts = crate::write::JsonFacts::of_view(view);
        let settings = bodies.moved_settings(settings);
        Self::write_hosted(&filled, (view, &pool), &settings, facts)
    }

    /// The write of `tree` without the fields that have no spelling.
    fn write_hosted<'t>(
        tree: &Tree,
        (view, pool): (crate::view::V<'t>, &'t crate::write::Pool),
        settings: &crate::write::Settings,
        facts: crate::write::JsonFacts,
    ) -> WriterResult {
        if !facts.unhosted_fields {
            return Self::write_lines(tree, (view, pool), settings, facts);
        }
        let unhosted = crate::write::unhosted_fields::Unhosted::of(view, &settings.extensions);
        let mut spelled = tree.clone_for_write_repair();
        spelled
            .document
            .with_mut(|document| unhosted.strip(document));
        let (arena, pool) = (crate::Arena::new(), crate::write::Pool::new());
        let document = spelled.document().in_arena(&arena);
        let stripped = crate::view::V::Doc(&document);
        let facts = crate::write::JsonFacts::of_view(stripped);
        let mut result = Self::write_lines(&spelled, (stripped, &pool), settings, facts);
        result.diagnostics = unhosted.with_losses(view, result.diagnostics);
        result
    }

    /// [`CarveWriter::write_spelled`] of `tree` without the line comments that its line blocks cannot hold.
    fn write_lines<'t>(
        tree: &Tree,
        (view, pool): (crate::view::V<'t>, &'t crate::write::Pool),
        settings: &crate::write::Settings,
        facts: crate::write::JsonFacts,
    ) -> WriterResult {
        if !facts.line_comments() {
            return Self::write_spelled(tree, (view, pool), settings, facts);
        }
        let write = |comments: Option<&LineBlockComments>| {
            let result = match comments {
                Some(comments) => Self::write_stripped(tree, comments, settings),
                None => Self::write_spelled(tree, (view, pool), settings, facts),
            };
            (result.output, result.diagnostics)
        };
        let (output, diagnostics) = without_line_comments(view, write);
        WriterResult {
            suppressed_diagnostics: 0,
            output,
            diagnostics,
        }
    }

    fn write_stripped(
        tree: &Tree,
        comments: &LineBlockComments,
        settings: &crate::write::Settings,
    ) -> WriterResult {
        let mut stripped = tree.clone_for_write_repair();
        stripped
            .document
            .with_mut(|document| crate::write::strip_line_comments(document, comments));
        let (arena, pool) = (crate::Arena::new(), crate::write::Pool::new());
        let document = stripped.document().in_arena(&arena);
        let view = crate::view::V::Doc(&document);
        let facts = crate::write::JsonFacts::of_view(view);
        let settings = comments.moved_settings(settings);
        Self::write_spelled(&stripped, (view, &pool), &settings, facts)
    }

    /// The write of `tree`, whose view is `view` and which holds no field that has no spelling.
    fn write_spelled<'t>(
        tree: &Tree,
        (view, pool): (crate::view::V<'t>, &'t crate::write::Pool),
        settings: &crate::write::Settings,
        facts: crate::write::JsonFacts,
    ) -> WriterResult {
        if !facts.needs_normalizing() {
            let (output, diagnostics) = crate::write::write_owned_view(view, pool, settings, facts);
            return WriterResult {
                suppressed_diagnostics: 0,
                output,
                diagnostics,
            };
        }
        let (output, diagnostics) = crate::write::write_owned_normalized(tree, settings, &facts);
        WriterResult {
            suppressed_diagnostics: 0,
            output,
            diagnostics,
        }
    }
}

/// C2-W-001: the writer reads a supplied sidecar with its tree before it
/// writes, judging each fact by the type of the node its entry names.
fn read_layout(doc: crate::view::V<'_>, layout: &super::SourceLayout) -> Result<(), Error> {
    use crate::write::node;
    super::layout::validate_for_tree(layout.as_value(), |path| {
        node::pointer(doc, path)
            .filter(|n| n.get("type").is_some())
            .map(node::kind)
    })
}

/// The JSON value of a tree's wire form; trees nest past the default recursion limit.
pub(crate) fn tree_value(json: &str) -> Result<serde_json::Value, Error> {
    super::json_text::read(json).map_err(|e| Error::Write {
        target: "carve".into(),
        message: e.to_string(),
        diagnostics: Vec::new(),
    })
}

/// The standard extensions this engine knows (`data/extensions.json`).
pub(crate) fn check_extensions(names: &[super::WriterExtension]) -> Result<(), Error> {
    match names.iter().find(|n| {
        !matches!(
            n.as_str(),
            "carve.tabs"
                | "carve.tab"
                | "carve.wiki"
                | "carve.cite"
                | "carve.imgFence.img"
                | "carve.imgFence.image"
        ) && super::extensions::standard(n.as_str()).is_none()
    }) {
        Some(n) => Err(Error::option(
            "extensions",
            format!("unknown standard extension {n}"),
        )),
        None => Ok(()),
    }
}

/// Writers by target name. [`Writers::default`] holds the built-in writers.
#[derive(Clone)]
#[non_exhaustive]
pub struct Writers {
    by_target: BTreeMap<String, Arc<dyn Writer>>,
}

impl Default for Writers {
    fn default() -> Self {
        let mut by_target: BTreeMap<String, Arc<dyn Writer>> = BTreeMap::new();
        by_target.insert("html".into(), Arc::new(HtmlWriter));
        by_target.insert("carve".into(), Arc::new(CarveWriter));
        for &target in crate::export::EXPORT_TARGETS {
            by_target.insert(
                target.as_str().into(),
                Arc::new(crate::export::ExportWriter::new(target)),
            );
        }
        Self { by_target }
    }
}

impl std::fmt::Debug for Writers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.by_target.keys()).finish()
    }
}

impl Writers {
    /// Adds a writer.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] when a writer already has the target name, or the
    /// name is one the exports reserve (`markdown`, `plain`, `ansi`).
    pub fn register(&mut self, writer: Arc<dyn Writer>) -> Result<(), Error> {
        let target = writer.target().to_string();
        if target.parse::<crate::export::Target>().ok().is_some() {
            return Err(Error::option(
                "writers",
                format!("the target {target} is reserved"),
            ));
        }
        if self.by_target.contains_key(&target) {
            return Err(Error::option(
                "writers",
                format!("a writer for {target} is already registered"),
            ));
        }
        self.by_target.insert(target, writer);
        Ok(())
    }

    /// The registered target names, sorted.
    #[must_use]
    pub fn targets(&self) -> Vec<&str> {
        self.by_target.keys().map(String::as_str).collect()
    }

    /// The writer of a target.
    #[must_use]
    pub fn get(&self, target: &str) -> Option<&Arc<dyn Writer>> {
        self.by_target.get(target)
    }
}
