//! `importDocument` (C2-M-001, C2-T-005): HTML to a 0.2 tree and the record.

use super::{Entry, Error, Tree};
use serde_json::Value;
use std::collections::BTreeMap;

mod djot_keys;
mod fragments;
pub(super) mod heading_ids;

/// The editor that wrote the HTML, the option `adapter` (C2-M-102).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImportAdapter {
    /// Selects the `Generic` form.
    #[default]
    Generic,
    /// Selects the `Tiptap` form.
    Tiptap,
    /// Selects the `Prosemirror` form.
    Prosemirror,
    /// Selects the `Ckeditor` form.
    Ckeditor,
    /// Selects the `Tinymce` form.
    Tinymce,
    /// Selects the `Word` form.
    Word,
    /// Selects the `GoogleDocs` form.
    GoogleDocs,
}

impl ImportAdapter {
    /// Every adapter, in the order of `data/import-html.json`'s option row.
    pub const ALL: [Self; 7] = [
        Self::Generic,
        Self::Tiptap,
        Self::Prosemirror,
        Self::Ckeditor,
        Self::Tinymce,
        Self::Word,
        Self::GoogleDocs,
    ];

    /// The option value of the adapter.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Generic => "generic",
            Self::Tiptap => "tiptap",
            Self::Prosemirror => "prosemirror",
            Self::Ckeditor => "ckeditor",
            Self::Tinymce => "tinymce",
            Self::Word => "word",
            Self::GoogleDocs => "google-docs",
        }
    }

    /// The adapter an option value names.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }

    /// C2-M-102: `word` and `google-docs` run the note pass; the others read
    /// the input by the mapping alone.
    #[must_use]
    pub const fn runs_note_pass(self) -> bool {
        matches!(self, Self::Word | Self::GoogleDocs)
    }
}

/// The options of [`import_document`] (C2-M-066, C2-M-082). The input format
/// defaults to HTML, and `from` selects Markdown, GFM, or Djot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent import options
#[non_exhaustive]
pub struct ImportOptions {
    /// The format of the input document.
    pub from: super::ImportFormat,
    /// Keeps comments and raw elements as raw nodes (C2-M-065, C2-M-066).
    pub raw_html: bool,
    /// Makes every loss of the import an error (C2-M-082, C2-H-130).
    pub strict_losses: bool,
    /// The editor adapter (C2-M-102).
    pub adapter: ImportAdapter,
    /// Imports a table whose cells hold blocks as a list table (C2-M-112). HTML only.
    pub list_table: bool,
    /// Reads dollar math with the 0.1 rules (carve#7155). Markdown and GFM only.
    pub math: bool,
    /// The `labels` map the HTML was rendered with (C2-M-101): a tabs or
    /// code-group name the render generated from one is not imported as an
    /// authored name. Keys as for the render option (C2-H-125). HTML only.
    pub labels: BTreeMap<String, String>,
}

impl ImportOptions {
    /// Reads the options object of the JSON boundary: `from` is required and
    /// names a format of [`super::ImportFormat`]; `rawHtml` and
    /// `strictLosses` are booleans; `labels` maps label keys to text.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a missing or unknown `from`, an unknown option or
    /// a value of the wrong type.
    pub fn from_json(value: Option<&Value>) -> Result<Self, Error> {
        let Some(value) = value else {
            return Err(Error::option("from", "required"));
        };
        let Some(map) = value.as_object() else {
            return Err(Error::option("options", "the options are not an object"));
        };
        let mut out = Self::default();
        for (name, v) in map {
            match name.as_str() {
                "from" => {
                    let name = v
                        .as_str()
                        .ok_or_else(|| Error::option("from", "not a string"))?;
                    out.from = super::ImportFormat::from_name(name).ok_or_else(|| {
                        Error::option("from", format!("unknown value \"{name}\""))
                    })?;
                }
                "rawHtml" | "strictLosses" | "listTable" | "math" => {
                    let Some(b) = v.as_bool() else {
                        return Err(Error::option(name, "not a boolean"));
                    };
                    *out.switch(name) = b;
                }
                "labels" => out.labels = labels_from_json(v)?,
                "adapter" => {
                    out.adapter = v
                        .as_str()
                        .and_then(ImportAdapter::from_name)
                        .ok_or_else(|| Error::option(name, format!("unknown value {v}")))?;
                }
                _ => return Err(Error::option(name, "unknown option")),
            }
        }
        if !map.contains_key("from") {
            return Err(Error::option("from", "required"));
        }
        Ok(out)
    }

    /// C2-H-125: every key of `labels` is a label key of the render option.
    fn check_labels(&self) -> Result<(), Error> {
        match self.labels.keys().find(|k| !is_label_key(k)) {
            Some(k) => Err(Error::option("labels", format!("unknown label key {k}"))),
            None => Ok(()),
        }
    }

    fn switch(&mut self, name: &str) -> &mut bool {
        match name {
            "rawHtml" => &mut self.raw_html,
            "listTable" => &mut self.list_table,
            "math" => &mut self.math,
            _ => &mut self.strict_losses,
        }
    }
}

/// A lone CR of Djot input becomes LF as in 0.1, keeping every offset and line number (carve#7278).
fn djot_line_ends(input: &str, format: super::ImportFormat) -> std::borrow::Cow<'_, str> {
    if format == super::ImportFormat::Djot && input.contains('\r') {
        std::borrow::Cow::Owned(lone_cr_to_lf(input))
    } else {
        std::borrow::Cow::Borrowed(input)
    }
}

/// `input` with each CR not followed by LF replaced by LF; the byte length stays.
fn lone_cr_to_lf(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut from = 0;
    for (at, _) in input.match_indices('\r') {
        if bytes.get(at + 1) != Some(&b'\n') {
            out.push_str(&input[from..at]);
            out.push('\n');
            from = at + 1;
        }
    }
    out.push_str(&input[from..]);
    out
}

fn is_label_key(key: &str) -> bool {
    crate::tables::DEFAULT_LABELS.iter().any(|(k, _)| *k == key)
}

fn labels_from_json(v: &Value) -> Result<BTreeMap<String, String>, Error> {
    let Some(map) = v.as_object() else {
        return Err(Error::option("labels", "not an object"));
    };
    map.iter()
        .map(|(k, text)| {
            if !is_label_key(k) {
                return Err(Error::option("labels", format!("unknown label key {k}")));
            }
            text.as_str()
                .map(|t| (k.clone(), t.to_owned()))
                .ok_or_else(|| Error::option("labels", format!("{k} is not a string")))
        })
        .collect()
}

/// `allowLosses` and `maxLosses` as the importer reads them (C2-H-204,
/// C2-H-205).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LossOptions {
    /// Loss codes left out of the record; they count for neither
    /// `strict_losses` nor `max_losses`.
    pub allow_losses: Vec<String>,
    /// The number of losses the record keeps, 100 by default.
    pub max_losses: usize,
}

impl Default for LossOptions {
    fn default() -> Self {
        Self {
            allow_losses: Vec::new(),
            max_losses: crate::options::Options::default().max_losses,
        }
    }
}

/// The caller budgets of an HTML import: `maxNodes` (C2-M-114) and
/// `maxDepth` (carve-js#5846). An element of the body's top level stands at
/// depth 1; `html`, `head` and `body` do not count, and text and comments are
/// leaves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportBudget {
    /// The maximum imported HTML node count.
    pub max_nodes: Option<usize>,
    /// The maximum imported HTML nesting depth.
    pub max_depth: Option<usize>,
}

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

/// Import one GFM document for a directory migration. Link destinations are
/// checked after the entire output tree has been built.
///
/// # Errors
///
/// Returns an import or writer error if the document cannot be converted.
pub fn try_migrate_markdown_for_directory(source: &str) -> Result<Imported, Error> {
    super::Carve::new().import_from_with(
        source,
        super::ImportFormat::Gfm,
        &ImportOptions::default(),
        &LossOptions::default(),
        false,
        None,
    )
}

/// The directory import and its authored link destinations. The destination
/// map retains URL spellings that a later link audit may need to report.
///
/// # Errors
///
/// Returns an import or writer error if the document cannot be converted.
pub fn try_migrate_markdown_for_directory_with_destinations(
    source: &str,
) -> Result<(Imported, std::collections::HashMap<String, String>), Error> {
    let imported = try_migrate_markdown_for_directory(source)?;
    let mut destinations = std::collections::HashMap::new();
    let value: Value = serde_json::from_str(&super::encode_tree(&imported.tree)).map_err(|e| {
        Error::ImportInput {
            message: e.to_string(),
        }
    })?;
    collect_destinations(&value, &mut destinations);
    for (decoded, authored) in markdown_destinations(source) {
        if let Some(value) = destinations.get_mut(&decoded) {
            *value = authored;
        }
    }
    Ok((imported, destinations))
}

fn markdown_destinations(source: &str) -> Vec<(String, String)> {
    use comrak::nodes::NodeValue;
    let arena = comrak::Arena::new();
    let options = super::hub::directory_markdown_options(source);
    let document = comrak::parse_document(&arena, source, &options);
    let lines: Vec<&str> = source.split('\n').collect();
    let mut starts = vec![0];
    for (at, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(at + 1);
        }
    }
    let mut result = Vec::new();
    let mut code_lines = vec![false; lines.len() + 1];
    let mut referenced = std::collections::HashSet::new();
    for node in document.descendants() {
        let data = node.data.borrow();
        if matches!(data.value, NodeValue::CodeBlock(_)) {
            for line in data.sourcepos.start.line..=data.sourcepos.end.line.min(lines.len()) {
                if let Some(slot) = code_lines.get_mut(line) {
                    *slot = true;
                }
            }
        }
        let destination = match &data.value {
            NodeValue::Link(link) | NodeValue::Image(link) => &link.url,
            _ => continue,
        };
        referenced.insert(destination.to_owned());
        if let Some(raw) = node_source(source, &starts, data.sourcepos)
            && let Some(authored) = inline_destination(raw, destination)
        {
            result.push((destination.to_owned(), authored));
        }
    }
    for (line_number, line) in lines.iter().enumerate() {
        if code_lines.get(line_number + 1) == Some(&true) {
            continue;
        }
        if let Some((decoded, authored)) = reference_destination(line)
            && referenced.contains(&decoded)
        {
            result.push((decoded, authored));
        }
    }
    result
}

fn node_source<'a>(
    source: &'a str,
    starts: &[usize],
    pos: comrak::nodes::Sourcepos,
) -> Option<&'a str> {
    let start = starts
        .get(pos.start.line.checked_sub(1)?)?
        .checked_add(pos.start.column.checked_sub(1)?)?;
    let end = starts
        .get(pos.end.line.checked_sub(1)?)?
        .checked_add(pos.end.column)?;
    let bounded = source.get(start..end)?;
    if bounded.contains("](") && !bounded.ends_with(')') {
        source.get(start..)
    } else {
        Some(bounded)
    }
}

fn inline_destination(raw: &str, destination: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes.get(i) == Some(&b']') && bytes.get(i + 1) == Some(&b'(') {
            let (_, authored, angle) = markdown_destination(raw, i + 2)?;
            if normalized_destination(&authored, angle).as_deref() == Some(destination) {
                return Some(authored);
            }
        }
    }
    None
}

fn reference_destination(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 || !trimmed.starts_with('[') {
        return None;
    }
    let (_, after) = trimmed
        .split_once("]: ")
        .or_else(|| trimmed.split_once("]:"))?;
    let raw = after.trim_start();
    let (authored, angle) = if let Some(value) = raw.strip_prefix('<') {
        (value.split_once('>')?.0, true)
    } else {
        (raw.split(char::is_whitespace).next()?, false)
    };
    Some((
        normalized_destination(authored, angle)?,
        authored.to_owned(),
    ))
}

fn normalized_destination(authored: &str, angle: bool) -> Option<String> {
    let probe = if angle {
        format!("[x](<{authored}>)")
    } else {
        format!("[x]({authored})")
    };
    let arena = comrak::Arena::new();
    let document = comrak::parse_document(&arena, &probe, &comrak::Options::default());
    document.descendants().find_map(|node| {
        if let comrak::nodes::NodeValue::Link(link) = &node.data.borrow().value {
            Some(link.url.clone())
        } else {
            None
        }
    })
}

fn markdown_destination(source: &str, after: usize) -> Option<(usize, String, bool)> {
    let bytes = source.as_bytes();
    let mut start = after;
    while bytes.get(start).is_some_and(u8::is_ascii_whitespace) {
        start += 1;
    }
    let angle = bytes.get(start) == Some(&b'<');
    if angle {
        start += 1;
    }
    let mut end = start;
    let mut depth = 0usize;
    while let Some(&byte) = bytes.get(end) {
        if byte == b'\\' && bytes.get(end + 1).is_some() {
            end += 2;
            continue;
        }
        if angle && byte == b'>' {
            break;
        }
        if !angle {
            if byte == b'(' {
                depth += 1;
            } else if byte == b')' {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if byte.is_ascii_whitespace() {
                break;
            }
        }
        end += 1;
    }
    let authored = source.get(start..end)?;
    Some((end, authored.to_owned(), angle))
}

fn collect_destinations(value: &Value, out: &mut std::collections::HashMap<String, String>) {
    match value {
        Value::Object(object) => {
            for key in ["href", "src"] {
                if let Some(destination) = object.get(key).and_then(Value::as_str) {
                    out.entry(destination.to_owned())
                        .or_insert_with(|| destination.to_owned());
                }
            }
            for child in object.values() {
                collect_destinations(child, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_destinations(item, out);
            }
        }
        _ => {}
    }
}

/// The parsed depth up to which [`run`] builds without its own thread. Up to
/// it the build needs no more stack than the writer that runs on the caller anyway.
const INLINE_DEPTH: usize = 64;

struct RunExtras<'a> {
    /// The text the caller imports.
    source: &'a str,
    labels: Option<&'a BTreeMap<String, String>>,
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
            source: html,
            labels: None,
            carrier: None,
        },
    )?;
    edit(&mut imported.tree);
    let built = Built {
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
    let limited = |limit| match limit {
        crate::import::Limit::Nodes => Error::ImportLimit,
        crate::import::Limit::Depth => Error::ImportDepthLimit,
    };
    let refused =
        |r: crate::import::Refused| r.1.map_or(Error::ImportInput { message: r.0 }, limited);
    // A panic is an error, on the caller as from the thread's join.
    let failed = |_| Error::ImportInput {
        message: "the import failed".into(),
    };
    let mut parsed = std::panic::catch_unwind(|| crate::import::parse_dom(html)).map_err(failed)?;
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
            adapter.runs_note_pass(),
            list_table,
            edges,
            extras.labels,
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
            .map_err(|e| Error::ImportInput {
                message: e.to_string(),
            })?
            .join()
            .map_err(failed)?
    })
}

/// `importDocument` (C2-M-001) on `Carve::default()`.
///
/// # Errors
///
/// As [`super::Carve::import_document`].
pub fn import_document(html: &str, opts: &ImportOptions) -> Result<Imported, Error> {
    super::Carve::default().import_document(html, opts)
}

impl super::Carve {
    /// `importDocument` (C2-M-001): the tree of an input selected by `opts.from`, its source
    /// written by the `carve` writer of this host, and the record.
    ///
    /// # Errors
    ///
    /// [`Error::ImportInput`] for an input the importer refuses (C2-M-006);
    /// [`Error::Render`] for an importer or writer loss under `strict_losses`
    /// (C2-M-082, C2-T-034); [`Error::Write`] for a writer loss without it.
    pub fn import_document(&self, html: &str, opts: &ImportOptions) -> Result<Imported, Error> {
        self.import_document_with(html, opts, &LossOptions::default())
    }

    /// [`Carve::import_document`](super::Carve::import_document) with `allowLosses` and `maxLosses`
    /// (C2-H-204, C2-H-205).
    ///
    /// # Errors
    ///
    /// As [`Carve::import_document`](super::Carve::import_document); an allowed loss fails no strict import.
    pub fn import_document_with(
        &self,
        html: &str,
        opts: &ImportOptions,
        limits: &LossOptions,
    ) -> Result<Imported, Error> {
        if opts.from == super::ImportFormat::Html {
            self.import_html(html, opts, limits, ImportBudget::default())
        } else {
            self.import_from(html, opts.from, opts, limits)
        }
    }

    /// Import HTML with a caller node budget (C2-M-114). Every parsed node and
    /// table slot covered by a span counts toward `max_nodes`.
    ///
    /// # Errors
    ///
    /// [`Error::ImportLimit`] when the budget is exceeded, or as
    /// [`Carve::import_document_with`](super::Carve::import_document_with) otherwise.
    pub fn import_document_with_node_budget(
        &self,
        html: &str,
        opts: &ImportOptions,
        limits: &LossOptions,
        max_nodes: usize,
    ) -> Result<Imported, Error> {
        let budget = ImportBudget {
            max_nodes: Some(max_nodes),
            max_depth: None,
        };
        self.import_document_with_budget(html, opts, limits, budget)
    }

    /// Import HTML with the caller budgets `maxNodes` (C2-M-114) and
    /// `maxDepth` (carve-js#5846). Both run before the engine's own limits.
    ///
    /// # Errors
    ///
    /// [`Error::ImportLimit`] when the node budget is exceeded,
    /// [`Error::ImportDepthLimit`] when an element nests deeper than
    /// `max_depth`, or as [`Carve::import_document_with`](super::Carve::import_document_with) otherwise.
    pub fn import_document_with_budget(
        &self,
        html: &str,
        opts: &ImportOptions,
        limits: &LossOptions,
        budget: ImportBudget,
    ) -> Result<Imported, Error> {
        if opts.from != super::ImportFormat::Html {
            return Err(Error::option("from", "HTML only with an import budget"));
        }
        self.import_html(html, opts, limits, budget)
    }

    fn import_html(
        &self,
        html: &str,
        opts: &ImportOptions,
        limits: &LossOptions,
        budget: ImportBudget,
    ) -> Result<Imported, Error> {
        opts.check_labels()?;
        let imported = run(
            html,
            opts.raw_html,
            opts.adapter,
            opts.list_table,
            budget,
            crate::import::Edges::Html,
            RunExtras {
                source: html,
                labels: Some(&opts.labels),
                carrier: None,
            },
        )?;
        let built = Built {
            diagnostics: imported.diagnostics,
            facts: imported.facts,
            tree: imported.tree,
        };
        self.finish_import(built, opts, limits, Vec::new(), false)
    }

    /// `importDocument` of Markdown, GFM, Djot or HTML (carve-js#5074): the
    /// library HTML of the input through the HTML importer, raw HTML kept.
    ///
    /// # Errors
    ///
    /// As [`Carve::import_document_with`](super::Carve::import_document_with).
    pub fn import_from(
        &self,
        input: &str,
        format: super::ImportFormat,
        opts: &ImportOptions,
        limits: &LossOptions,
    ) -> Result<Imported, Error> {
        self.import_from_with(input, format, opts, limits, true, None)
    }

    /// [`Carve::import_from`](super::Carve::import_from) of Markdown or GFM keeping the anchors of the
    /// published page (carve#7116): `ids` holds one id per heading in
    /// document order, and each id the renderer would not generate becomes
    /// the heading's authored id.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for another format or an empty id or one with
    /// whitespace; [`Error::ImportInput`] when `ids` does not hold one id per
    /// heading; otherwise as [`Carve::import_from`](super::Carve::import_from).
    pub fn import_from_with_heading_ids(
        &self,
        input: &str,
        format: super::ImportFormat,
        opts: &ImportOptions,
        limits: &LossOptions,
        ids: &[String],
    ) -> Result<Imported, Error> {
        if !matches!(
            format,
            super::ImportFormat::Markdown | super::ImportFormat::Gfm
        ) {
            return Err(Error::option("preserveHeadingIds", "Markdown or GFM only"));
        }
        heading_ids::check(ids)?;
        self.import_from_with(input, format, opts, limits, true, Some(ids))
    }

    fn import_from_with(
        &self,
        input: &str,
        format: super::ImportFormat,
        opts: &ImportOptions,
        limits: &LossOptions,
        repair_local_fragments: bool,
        published_ids: Option<&[String]>,
    ) -> Result<Imported, Error> {
        let markdown = matches!(
            format,
            super::ImportFormat::Markdown | super::ImportFormat::Gfm
        );
        if opts.math && !markdown {
            return Err(Error::option("math", "Markdown or GFM only"));
        }
        if format == super::ImportFormat::Html {
            return self.import_html(input, opts, limits, ImportBudget::default());
        }
        if opts.list_table {
            return Err(Error::option("listTable", "HTML only"));
        }
        let lf_input = djot_line_ends(input, format);
        let input = lf_input.as_ref();
        let mut sink = super::hub::Sink::with_math(opts.math);
        let html = super::hub::to_html(input, format, &mut sink)?;
        let has_local_fragment = format == super::ImportFormat::Gfm && html.contains("href=\"#");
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
                source: input,
                labels: None,
                carrier: prepares_dom(format, input, &sink).then_some((input, &mut sink)),
            },
        )?;
        let mut diagnostics = imported.diagnostics;
        let mut tree = super::hub::finish(imported.tree, &sink, &mut diagnostics);
        if let Some(ids) = published_ids {
            heading_ids::apply(&mut tree, ids)?;
        }
        if format == super::ImportFormat::Gfm {
            super::hub::resolve_abbreviations(&mut tree);
        }
        hub_diagnostics(&mut diagnostics, input, format, &sink);
        if repair_local_fragments && has_local_fragment {
            diagnostics.extend(fragments::rewrite(self, &mut tree));
        }
        let assessed = std::mem::take(&mut sink.assessments);
        let built = Built {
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

    fn finish_import(
        &self,
        imported: Built,
        opts: &ImportOptions,
        limits: &LossOptions,
        assessed: Vec<super::hub::assess::Assessed>,
        djot: bool,
    ) -> Result<Imported, Error> {
        // The importer already owns the checked JSON value. The writer reads it
        // directly; the public tree builds its wire form only when requested.
        let settings = crate::write::Settings {
            extensions: self
                .standard
                .tabs
                .then(|| "carve.tabs".to_string())
                .into_iter()
                .collect(),
            ..crate::write::Settings::default()
        };
        let facts = imported
            .facts
            .unwrap_or_else(|| crate::write::JsonFacts::of_imported(&imported.tree));
        let (source, writer_diagnostics) =
            crate::write::write_imported(&imported.tree, &settings, facts);
        let allowed = |e: &Entry| {
            e.channel == "render-loss"
                && limits
                    .allow_losses
                    .iter()
                    .any(|code| code == e.code.as_str())
        };
        let mut diagnostics = imported.diagnostics;
        diagnostics.extend(writer_diagnostics);
        if djot {
            let key_losses = djot_keys::missing(&imported.tree, &source, &diagnostics);
            diagnostics.extend(key_losses);
        }
        // carve#7059: the construct assessments come first, the losses after them. An allowed
        // loss still lowers the fidelity of its construct, as in carve-js.
        let mut entries = if assessed.is_empty() {
            Vec::new()
        } else {
            let counts = |kind: &str| facts.nodes(kind).unwrap_or(0);
            super::hub::assess::finish(assessed, &diagnostics, &imported.tree, &counts)
        };
        diagnostics.retain(|e| !allowed(e));
        entries.append(&mut diagnostics);
        let mut diagnostics = entries;
        let tree = Tree::trusted_imported_value(imported.tree).map_err(|e| Error::ImportInput {
            message: format!("the imported tree cannot be decoded: {e}"),
        })?;
        if opts.strict_losses {
            let codes = losses(&diagnostics);
            if !codes.is_empty() {
                return Err(Error::Render { codes });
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

/// An import's tree and record before the write.
struct Built {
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
    if format == super::ImportFormat::Djot {
        diagnostics.extend(sink.djot_notes.losses(input));
        diagnostics.extend(sink.djot_unresolved_losses.iter().cloned());
        diagnostics.extend(sink.djot_whitespace_losses.iter().cloned());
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
                range: Some(super::record::Range {
                    start_offset: start,
                    end_offset: end.max(start),
                }),
                file: None,
                foreign_type: Some("htmlText".into()),
                included_by: Vec::new(),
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
}

fn losses(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .filter(|e| e.channel == "render-loss")
        .map(|e| e.code.to_string())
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
        let opts = crate::api::Options {
            heading_shift: 1,
            ..crate::api::Options::default()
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
