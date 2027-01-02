//! `importDocument` (C2-M-001, C2-T-005): HTML to a 0.2 tree and the record.

use super::{Entry, Error, ImportInputReason, ImportLimitOption, Tree};
use crate::import::list_table_hint;
#[cfg(carve_internal)]
use serde_json::Value;

mod bbcode;
mod byte_order_mark;
#[cfg(any(carve_internal, feature = "fs"))]
mod directory;
mod djot_keys;
mod fragments;
mod heading_anchors;
pub(super) mod heading_ids;
mod options;
mod target_options;
#[cfg(any(carve_internal, feature = "fs"))]
pub use directory::try_migrate_markdown_for_directory;
#[cfg(carve_internal)]
pub use directory::try_migrate_markdown_for_directory_with_destinations;
#[cfg(feature = "fs")]
pub(crate) use fragments::{heading_aliases, rendered_ids};
#[cfg(carve_internal)]
pub use options::ImportOptions;
#[cfg(not(carve_internal))]
pub(crate) use options::ImportOptions;
use options::djot_line_ends;
pub use options::{Abbreviations, ImportAdapter, MarkdownDialect};
pub(crate) use options::{ImportBudget, LossOptions};
pub use target_options::{
    BbcodeImportOptions, CommonImportOptions, DjotImportOptions, GfmImportOptions,
    HtmlImportOptions, ImportTargetOptions, MarkdownImportOptions,
};

/// The imported tree, its canonical Carve source, and the record of the
/// importer followed by that of the writer (C2-M-001, C2-T-005).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Imported {
    /// The resulting typed document tree.
    pub tree: Tree,
    /// The imported or written Carve source.
    pub source: String,
    /// Diagnostics emitted by this operation.
    pub diagnostics: Vec<Entry>,
    /// The losses past `max_losses` (C2-H-205).
    pub suppressed_diagnostics: usize,
}

/// The parsed depth up to which [`run`] builds without its own thread. Up to
/// it the build needs no more stack than the writer that runs on the caller anyway.
const INLINE_DEPTH: usize = 64;

struct RunExtras<'a> {
    /// The format the caller imports, which every refusal names.
    from: super::ImportFormat,
    /// The text the caller imports.
    source: &'a str,
    labels: Option<&'a crate::labels::Labels>,
    alignment_classes: Option<&'a crate::import::AlignmentClasses>,
    carrier: Option<(&'a str, &'a mut super::hub::Sink)>,
}

/// [`import_document`] with default options and `edit` applied to the tree
/// before the writer reads it.
pub(crate) fn import_document_edited(
    html: &str,
    edit: impl FnOnce(&mut crate::import::value::Value),
) -> Result<Imported, Error> {
    let opts = ImportOptions::default();
    let mut imported = run(
        html,
        opts.raw_html,
        opts.adapter,
        opts.list_table,
        ImportBudget::default(),
        crate::import::Edges::Html,
        RunExtras {
            from: super::ImportFormat::Html,
            source: html,
            labels: None,
            alignment_classes: None,
            carrier: None,
        },
    )?;
    edit(&mut imported.tree);
    let built = Built {
        from: super::ImportFormat::Html,
        tree: imported.tree,
        diagnostics: imported.diagnostics,
        facts: None,
    };
    super::Carve::default().finish_import(built, &opts, &LossOptions::default(), Vec::new(), false)
}

fn run(
    html: &str,
    raw_html: bool,
    adapter: ImportAdapter,
    list_table: bool,
    budget: ImportBudget,
    edges: crate::import::Edges,
    extras: RunExtras<'_>,
) -> Result<crate::import::Imported, Error> {
    let from = extras.from;
    let limited = |limit| match limit {
        crate::import::Limit::Nodes => Error::ImportLimit {
            from,
            option: ImportLimitOption::MaxNodes,
            limit: budget.max_nodes.unwrap_or_default(),
        },
        crate::import::Limit::Depth => Error::ImportLimit {
            from,
            option: ImportLimitOption::MaxDepth,
            limit: budget.max_depth.unwrap_or_default(),
        },
    };
    let refused = |r: crate::import::Refused| {
        r.1.map_or_else(
            || Error::import_input(from, ImportInputReason::TooDeep, r.0),
            limited,
        )
    };
    // A panic is an error, on the caller as from the thread's join.
    let failed =
        |_| Error::import_input(from, ImportInputReason::InvalidInput, "the import failed");
    let guarded = extras.carrier.is_none();
    let mut parsed =
        std::panic::catch_unwind(|| crate::import::parse_dom(html, guarded)).map_err(failed)?;
    parsed.draw_on(extras.source);
    if let Some((input, sink)) = extras.carrier {
        super::hub::prepare_carriers(&mut parsed, input, sink);
    }
    // The caller's budgets run before the engine's depth guard (carve-js#5846).
    crate::import::within_budget(&mut parsed, budget.max_nodes, budget.max_depth)
        .map_err(limited)?;
    let parsed = crate::import::within_engine_depth(parsed).map_err(refused)?;
    // A shallow tree builds on the caller's stack: the thread costs a fresh
    // stack mapping per call. wasm32 targets have no threads at all.
    let inline = parsed.depth <= INLINE_DEPTH || cfg!(target_family = "wasm");
    let import = || {
        crate::import::build(
            html,
            parsed,
            raw_html,
            adapter,
            list_table,
            edges,
            crate::import::BuildOptions {
                labels: extras.labels,
                alignment_classes: extras.alignment_classes,
                from,
            },
        )
        .map_err(refused)
    };
    if inline {
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(import)).map_err(failed)?;
    }
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn_scoped(scope, import)
            .map_err(|e| Error::import_input(from, ImportInputReason::InvalidInput, e.to_string()))?
            .join()
            .map_err(failed)?
    })
}

/// C2-H-204, C2-H-125, C2-M-114: the loss codes, label keys and HTML budgets an import call refuses.
fn check_call(
    opts: &ImportOptions,
    limits: &LossOptions,
    format: super::ImportFormat,
) -> Result<(), Error> {
    super::options::check_loss_codes(&limits.allow_losses)?;
    if let Some(labels) = &opts.labels {
        labels.check()?;
    }
    opts.check_budget_format(format)?;
    if format == super::ImportFormat::Html {
        return Ok(());
    }
    if opts.adapter != ImportAdapter::Generic {
        return Err(Error::option("adapter", "HTML only"));
    }
    if opts.list_table {
        return Err(Error::option("listTable", "HTML only"));
    }
    if !opts.alignment_classes.is_empty() {
        return Err(Error::option("alignmentClasses", "HTML only"));
    }
    Ok(())
}

/// `importDocument` (C2-M-001) on `Carve::default()`.
///
/// # Errors
///
/// As [`super::Carve::import_document`].
pub fn import_document(input: &str, opts: impl ImportTargetOptions) -> Result<Imported, Error> {
    opts.import_with(&super::Carve::default(), input)
}

impl super::Carve {
    /// `importDocument` (C2-M-001): the tree of an input selected by `opts.from`, its source
    /// written by the `carve` writer of this host, and the record.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for an option the format does not read, or an empty
    /// heading id or one with whitespace; [`Error::ImportInput`] for an input
    /// the importer refuses (C2-M-006) or `preserve_heading_ids` without one id
    /// per heading; [`Error::ImportLimit`] past `max_nodes`
    /// or `max_depth`; [`Error::Render`] for an importer or writer
    /// loss under `strict_losses` (C2-M-082, C2-T-034); [`Error::Write`] for a
    /// writer loss without it.
    pub fn import_document(
        &self,
        input: &str,
        opts: impl ImportTargetOptions,
    ) -> Result<Imported, Error> {
        opts.import_with(self, input)
    }

    pub(crate) fn import_document_flat(
        &self,
        input: &str,
        opts: &ImportOptions,
    ) -> Result<Imported, Error> {
        let limits = opts.limits();
        if opts.preserve_heading_ids.is_some()
            && !matches!(
                opts.from,
                super::ImportFormat::Markdown | super::ImportFormat::Gfm
            )
        {
            return Err(Error::option("preserveHeadingIds", "Markdown or GFM only"));
        }
        if opts.from == super::ImportFormat::Bbcode {
            return bbcode::import(self, input, opts, &limits);
        }
        let ids = opts.preserve_heading_ids.as_deref();
        if let Some(ids) = ids {
            heading_ids::check(ids)?;
        }
        self.import_from_with(input, opts, &limits, true, ids)
    }

    fn import_html(
        &self,
        html: &str,
        opts: &ImportOptions,
        limits: &LossOptions,
        budget: ImportBudget,
    ) -> Result<Imported, Error> {
        super::options::check_loss_codes(&limits.allow_losses)?;
        opts.alignment_classes.validate()?;
        let imported = run(
            html,
            opts.raw_html,
            opts.adapter,
            opts.list_table,
            budget,
            crate::import::Edges::Html,
            RunExtras {
                from: super::ImportFormat::Html,
                source: html,
                labels: opts.labels.as_ref(),
                alignment_classes: Some(&opts.alignment_classes),
                carrier: None,
            },
        )?;
        let built = Built {
            from: super::ImportFormat::Html,
            diagnostics: imported.diagnostics,
            facts: imported.facts,
            tree: imported.tree,
        };
        self.finish_import(built, opts, limits, Vec::new(), false)
    }

    fn import_from_with(
        &self,
        input: &str,
        opts: &ImportOptions,
        limits: &LossOptions,
        repair_local_fragments: bool,
        published_ids: Option<&[String]>,
    ) -> Result<Imported, Error> {
        match byte_order_mark::text_behind(input, opts.from) {
            Some(text) => byte_order_mark::counted(self.import_text(
                text,
                opts,
                limits,
                repair_local_fragments,
                published_ids,
            )),
            None => self.import_text(input, opts, limits, repair_local_fragments, published_ids),
        }
    }

    fn import_text(
        &self,
        input: &str,
        opts: &ImportOptions,
        limits: &LossOptions,
        repair_local_fragments: bool,
        published_ids: Option<&[String]>,
    ) -> Result<Imported, Error> {
        let format = opts.from;
        check_call(opts, limits, format)?;
        let markdown = matches!(
            format,
            super::ImportFormat::Markdown | super::ImportFormat::Gfm
        );
        if opts.math && !markdown {
            return Err(Error::option("math", "Markdown or GFM only"));
        }
        if format == super::ImportFormat::Html {
            return self.import_html(input, opts, limits, opts.budget());
        }
        let lf_input = djot_line_ends(input, format);
        let input = lf_input.as_ref();
        let mut sink = super::hub::Sink::with_math(opts.math);
        sink.dialect = opts.dialect;
        let html = super::hub::to_html(input, format, &mut sink)?;
        let has_local_fragment =
            format == super::ImportFormat::Gfm && fragments::possible(input, &html);
        let edges = if format == super::ImportFormat::Djot {
            crate::import::Edges::Djot
        } else {
            crate::import::Edges::Markdown
        };
        let imported = run(
            &html,
            true,
            opts.adapter,
            false,
            ImportBudget::default(),
            edges,
            RunExtras {
                from: format,
                source: input,
                labels: None,
                alignment_classes: None,
                carrier: prepares_dom(format, input, &sink).then_some((input, &mut sink)),
            },
        )?;
        let mut diagnostics = imported.diagnostics;
        let mut tree = super::hub::finish(imported.tree, &sink, &mut diagnostics);
        if let Some(ids) = published_ids {
            heading_ids::apply(&mut tree, ids, format)?;
        }
        if sink.abbreviations_on() {
            super::hub::resolve_abbreviations(&mut tree);
        }
        hub_diagnostics(&mut diagnostics, input, format, &sink);
        if repair_local_fragments && has_local_fragment {
            diagnostics.extend(fragments::rewrite(self, &mut tree));
        }
        let assessed = std::mem::take(&mut sink.assessments);
        let built = Built {
            from: format,
            tree,
            diagnostics,
            facts: None,
        };
        self.finish_import(
            built,
            opts,
            limits,
            assessed,
            format == super::ImportFormat::Djot,
        )
    }

    fn import_settings(&self) -> crate::write::Settings {
        crate::write::Settings {
            extensions: super::extensions::claimed_names(
                self.standard.tabs.then_some("carve.tabs").into_iter(),
            ),
            ..crate::write::Settings::default()
        }
    }

    fn write_import(&self, imported: &mut Built) -> (super::WriterResult, crate::write::JsonFacts) {
        // The importer already owns the checked JSON value. The writer reads it
        // directly; the public tree builds its wire form only when requested.
        let settings = self.import_settings();
        imported.tree.prepare_projection();
        let facts = imported
            .facts
            .unwrap_or_else(|| crate::write::JsonFacts::of_imported(&imported.tree));
        let (output, writer_losses) =
            crate::write::write_imported(&imported.tree, &settings, facts);
        let written = super::WriterResult {
            output,
            diagnostics: writer_losses,
            suppressed_diagnostics: 0,
        };
        (written, facts)
    }

    fn import_result(
        &self,
        mut imported: Built,
        assessed: Vec<super::hub::assess::Assessed>,
        djot: bool,
        list_table: bool,
    ) -> Result<Imported, Error> {
        let (mut written, facts) = self.write_import(&mut imported);
        // Only HTML input reads `listTable`.
        let hinted = if list_table || imported.from != super::ImportFormat::Html {
            std::collections::HashSet::new()
        } else {
            list_table_hint::hinted_cells(&imported.tree, &written.diagnostics)
        };
        let mut diagnostics = imported.diagnostics;
        let keys = djot.then(|| djot_keys::collapsed_keys(&imported.tree));
        let counts = |kind: &str| facts.nodes(kind).unwrap_or(0);
        let repair = !written.diagnostics.is_empty() && facts.has_code();
        // Assess the final losses. Only a repair needs the decoded document
        // before assessments, so clean imports keep their compact view.
        let (tree, mut entries) = if repair {
            let tree = decode_import(imported.tree, imported.from)?;
            written = self.repair_imported_code(&tree, written);
            written = super::CarveWriter::finish_losses(&tree, &self.import_options(), written);
            diagnostics.extend(crate::write::without_marks(written.diagnostics));
            let entries = if assessed.is_empty() {
                Vec::new()
            } else {
                let arena = crate::Arena::new();
                let doc = tree.document().in_arena(&arena);
                super::hub::assess::finish(
                    assessed,
                    &diagnostics,
                    crate::view::V::Doc(&doc),
                    &counts,
                )
            };
            (tree, entries)
        } else {
            written = self.finish_losses(&imported.tree, written);
            diagnostics.extend(crate::write::without_marks(written.diagnostics));
            let entries = super::hub::assess::finish(
                assessed,
                &diagnostics,
                crate::view::V::Imp(&imported.tree),
                &counts,
            );
            (decode_import(imported.tree, imported.from)?, entries)
        };
        if let Some(keys) = keys {
            let losses = djot_keys::missing(keys, &written.output, &diagnostics);
            diagnostics.extend(losses);
        }
        list_table_hint::name_option(&hinted, &mut diagnostics);
        entries.append(&mut diagnostics);
        Ok(Imported {
            tree,
            source: written.output,
            diagnostics: entries,
            suppressed_diagnostics: 0,
        })
    }

    fn repair_imported_code(
        &self,
        tree: &Tree,
        written: super::WriterResult,
    ) -> super::WriterResult {
        super::CarveWriter::repair_code(tree, &self.import_options(), written)
    }

    /// The options of a second write of an import.
    fn import_options(&self) -> super::WriteOptions {
        let mut options = super::WriteOptions::default();
        if self.standard.tabs {
            options
                .extensions
                .push(super::StandardExtension::Tabs.into());
        }
        options
    }

    /// `written`, the write of `tree`, finished as [`super::CarveWriter::finish_losses`] does.
    fn finish_losses(
        &self,
        tree: &crate::shared_value::Value,
        written: super::WriterResult,
    ) -> super::WriterResult {
        if written.diagnostics.is_empty() {
            return written;
        }
        let first = (written.output, written.diagnostics);
        let settings = self.import_settings();
        let arena = std::cell::OnceCell::new();
        let read_back = crate::write::ReadBack::new(&arena);
        let (output, diagnostics) = crate::write::finish_losses(
            crate::view::V::Imp(tree),
            &settings,
            first,
            &read_back,
            |escaped| Some(escaped.write_json(tree.to_json(), &settings)),
        );
        let (output, diagnostics) = crate::write::with_kept_links(
            crate::view::V::Imp(tree),
            (output, diagnostics),
            &read_back,
            |joined| Some(joined.write_json(crate::view::V::Imp(tree), &settings)),
        );
        let last = (output, diagnostics);
        let (output, diagnostics) =
            crate::write::with_false_signs(crate::view::V::Imp(tree), last, &read_back);
        super::WriterResult {
            output,
            diagnostics,
            ..written
        }
    }

    fn finish_import(
        &self,
        imported: Built,
        opts: &ImportOptions,
        limits: &LossOptions,
        assessed: Vec<super::hub::assess::Assessed>,
        djot: bool,
    ) -> Result<Imported, Error> {
        let from = imported.from;
        let Imported {
            tree,
            source,
            mut diagnostics,
            ..
        } = self.import_result(imported, assessed, djot, opts.list_table)?;
        // An allowed loss still lowers the fidelity of its construct (carve#7059).
        diagnostics.retain(|e| {
            e.channel != "render-loss"
                || !limits
                    .allow_losses
                    .iter()
                    .any(|code| code.as_str() == e.code.as_str())
        });
        // C2-M-082, C2-T-079, C2-T-085: an HTML or BBCode import refuses, and a GFM import with excess table cells;
        // the other formats mark each loss an error, as carve-js does.
        if opts.strict_losses {
            if matches!(
                from,
                super::ImportFormat::Html | super::ImportFormat::Bbcode
            ) || diagnostics.iter().any(super::hub::excess_cells::is_loss)
            {
                let lost = losses(&diagnostics);
                if !lost.is_empty() {
                    return Err(Error::Render { diagnostics: lost });
                }
            }
            for entry in diagnostics
                .iter_mut()
                .filter(|e| e.channel == "render-loss")
            {
                entry.severity = "error".into();
            }
        }
        let mut kept = 0usize;
        let mut suppressed_diagnostics = 0usize;
        diagnostics.retain(|e| {
            if e.channel != "render-loss" {
                return true;
            }
            kept += 1;
            suppressed_diagnostics += usize::from(kept > limits.max_losses);
            kept <= limits.max_losses
        });
        Ok(Imported {
            tree,
            source,
            diagnostics,
            suppressed_diagnostics,
        })
    }
}

fn decode_import(
    value: crate::import::value::Value,
    from: super::ImportFormat,
) -> Result<Tree, Error> {
    Tree::trusted_imported_value(value).map_err(|e| {
        Error::import_input(
            from,
            ImportInputReason::InvalidInput,
            format!("the imported tree cannot be decoded: {e}"),
        )
    })
}

/// An import's tree and record before the write.
struct Built {
    /// The format the caller imported.
    from: super::ImportFormat,
    tree: crate::import::value::Value,
    diagnostics: Vec<Entry>,
    /// The writer's facts of `tree`, where the importer gathered them.
    facts: Option<crate::write::JsonFacts>,
}

/// The record of a hub import in terms of the foreign input.
fn hub_diagnostics(
    diagnostics: &mut Vec<Entry>,
    input: &str,
    format: super::ImportFormat,
    sink: &super::hub::Sink,
) {
    if format != super::ImportFormat::Djot {
        // The hub writes this carrier itself.
        diagnostics.retain(|e| {
            e.code != "import-carrier-ignored" || !e.message.contains("data-carve-tight")
        });
    }
    // A range would index the intermediate HTML.
    for e in diagnostics.iter_mut() {
        if e.code.as_str().starts_with("import-") {
            e.range = None;
        }
    }
    if !sink.trimmed_raw_lines.is_empty() {
        let rows = trimmed_raw_spans(input, &sink.trimmed_raw_lines);
        diagnostics.splice(0..0, rows);
    }
    if !sink.fence_meta_lines.is_empty() {
        diagnostics.extend(super::hub::fence_meta::losses(
            input,
            &sink.fence_meta_lines,
        ));
    }
    if !sink.table_rows.is_empty() {
        diagnostics.extend(super::hub::excess_cells::losses(input, &sink.table_rows));
    }
    if format == super::ImportFormat::Djot {
        let line_ends = &sink.djot_line_ends;
        let read = if line_ends.is_empty() {
            std::borrow::Cow::Borrowed(input)
        } else {
            std::borrow::Cow::Owned(input.replace("\r\n", "\n"))
        };
        let mut djot = sink.djot_notes.losses(&read);
        djot.extend(sink.djot_unresolved_losses.iter().cloned());
        djot.extend(sink.djot_whitespace_losses.iter().cloned());
        djot.extend(sink.djot_marker_losses.iter().cloned());
        line_ends.map(&mut djot);
        diagnostics.extend(djot);
    }
}

/// carve#2804: one degraded row per input line whose raw span lost line-end whitespace.
fn trimmed_raw_spans(input: &str, lines: &[usize]) -> Vec<Entry> {
    let mut starts = vec![0];
    starts.extend(input.match_indices('\n').map(|(at, _)| at + 1));
    lines
        .iter()
        .map(|&line| {
            let start = starts.get(line.saturating_sub(1)).copied().unwrap_or(0);
            let end = starts.get(line).map_or(input.len(), |next| next - 1);
            Entry {
                code: "raw-span-whitespace-trimmed".into(),
                severity: "warning".into(),
                channel: "render-loss".into(),
                message: "A raw span ends a content line in whitespace, which Carve drops; \
                          the whitespace did not reach the converted source"
                    .into(),
                path: None,
                range: Some(super::record::ByteRange {
                    start_offset: start,
                    end_offset: end.max(start),
                }),
                file: None,
                foreign_type: Some("htmlText".into()),
                included_by: Vec::new(),
                mark: crate::api::WriterMark::None,
                assessment: None,
            }
        })
        .collect()
}

/// Whether the parsed HTML of a Markdown or Djot import needs the hub's
/// preparation: GFM carrier comments, or Djot nested links (carve#7237).
fn prepares_dom(format: super::ImportFormat, input: &str, sink: &super::hub::Sink) -> bool {
    (format == super::ImportFormat::Gfm && input.contains("<!-- carve:"))
        || sink.djot_nested_links.is_some()
        || sink.djot_note_like
        || sink.dialect.attributes
}

fn losses(entries: &[Entry]) -> Vec<Entry> {
    entries
        .iter()
        .filter(|e| e.channel == "render-loss")
        .cloned()
        .collect()
}

#[cfg(test)]
mod imported_wire_test {
    use super::{ImportOptions, import_document};

    #[test]
    fn imported_tree_encodes_on_first_request() -> Result<(), String> {
        let html = "<ul><li><p>a <em>b</em></p></li></ul>";
        let expected = crate::import::import_html(html, false, true)
            .map_err(|error| error.0)?
            .tree
            .to_string();
        let imported =
            import_document(html, &ImportOptions::default()).map_err(|error| error.to_string())?;
        assert!(imported.tree.json.get().is_none());
        assert_eq!(crate::api::encode_tree(&imported.tree), expected);
        assert!(imported.tree.json.get().is_some());
        Ok(())
    }

    #[test]
    fn imported_tree_decodes_on_first_request() -> Result<(), String> {
        let html = "<h1>t</h1><table><tr><td><strong>a</strong></td></tr></table>";
        let value = crate::import::import_html(html, false, true)
            .map_err(|error| error.0)?
            .tree;
        let eager = crate::api::Tree::trusted(value.into_json(), None)
            .map_err(|error| error.to_string())?;
        let imported =
            import_document(html, &ImportOptions::default()).map_err(|error| error.to_string())?;
        assert!(imported.tree.document.document.get().is_none());
        assert_eq!(imported.tree.document(), eager.document());
        let opts = crate::api::RenderOptions {
            heading_shift: 1,
            ..crate::api::RenderOptions::default()
        };
        assert_eq!(
            crate::api::render_tree(&imported.tree, &opts).map_err(|error| error.to_string())?,
            crate::api::render_tree(&eager, &opts).map_err(|error| error.to_string())?
        );
        Ok(())
    }

    /// Trees up to `INLINE_DEPTH` build on the caller, deeper ones on their own thread; both read alike.
    #[test]
    fn trees_on_both_sides_of_the_inline_depth_import_alike() -> Result<(), String> {
        for n in super::INLINE_DEPTH - 4..super::INLINE_DEPTH + 4 {
            let html = format!(
                "{}<p>a <em>b</em></p>{}",
                "<blockquote>".repeat(n),
                "</blockquote>".repeat(n)
            );
            let imported = import_document(&html, &ImportOptions::default())
                .map_err(|error| error.to_string())?;
            assert_eq!(
                imported.source.trim_end(),
                format!("{}a /b/", "> ".repeat(n)),
                "{n}"
            );
        }
        Ok(())
    }
}
