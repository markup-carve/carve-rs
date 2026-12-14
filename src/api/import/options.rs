//! Import settings and caller budgets.

use super::super::{Error, ImportFormat};
#[cfg(carve_internal)]
use super::Value;
use crate::option_names::option_names;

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

option_names!(ImportAdapter, "adapter",
    Generic => "generic",
    Tiptap => "tiptap",
    Prosemirror => "prosemirror",
    Ckeditor => "ckeditor",
    Tinymce => "tinymce",
    Word => "word",
    GoogleDocs => "google-docs",
);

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

    /// C2-M-102: `word` and `google-docs` run the note pass; the others read
    /// the input by the mapping alone.
    pub(crate) const fn runs_note_pass(self) -> bool {
        matches!(self, Self::Word | Self::GoogleDocs)
    }
}

/// Whether Markdown and GFM import read `*[ABBR]: expansion` as an abbreviation
/// definition (JSON option `abbreviations`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Abbreviations {
    /// The format's default: on for GFM, off for Markdown (the option left out).
    #[default]
    Auto,
    /// Definitions are read (`abbreviations: true`).
    On,
    /// Definitions stay text (`abbreviations: false`).
    Off,
}

impl Abbreviations {
    /// Whether definitions are read in a GFM (`gfm`) or Markdown import.
    #[must_use]
    pub const fn reads(self, gfm: bool) -> bool {
        match self {
            Self::Auto => gfm,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// The 0.1 Markdown dialect switches of Markdown and GFM import (carve-js `ImportOptions`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent switches
#[non_exhaustive]
pub struct MarkdownDialect {
    /// `==x==` is a highlight (JSON option `highlight`).
    pub highlight: bool,
    /// `^x^` is a superscript (JSON option `superscript`).
    pub superscript: bool,
    /// A `:::` line opens or closes a div as Carve reads it (JSON option `fencedDivs`).
    pub fenced_divs: bool,
    /// `{...}` lists Carve reads as attributes, and `[text]{...}` spans (JSON option `attributes`).
    pub attributes: bool,
    /// `^[body]` is an inline footnote (JSON option `inlineFootnotes`).
    pub inline_footnotes: bool,
    /// `*[ABBR]: expansion` defines an abbreviation (JSON option `abbreviations`).
    pub abbreviations: Abbreviations,
}

impl MarkdownDialect {
    /// The JSON option names, in the order carve-js checks them.
    pub(crate) const NAMES: [&'static str; 6] = [
        "highlight",
        "superscript",
        "fencedDivs",
        "attributes",
        "inlineFootnotes",
        "abbreviations",
    ];

    /// Sets one switch by its JSON option name; `false` for a name that is not a switch.
    pub(crate) fn set(&mut self, name: &str, on: bool) -> bool {
        match name {
            "highlight" => self.highlight = on,
            "superscript" => self.superscript = on,
            "fencedDivs" => self.fenced_divs = on,
            "attributes" => self.attributes = on,
            "inlineFootnotes" => self.inline_footnotes = on,
            "abbreviations" => {
                self.abbreviations = if on {
                    Abbreviations::On
                } else {
                    Abbreviations::Off
                };
            }
            _ => return false,
        }
        true
    }

    /// The first switch a call sets, by JSON option name; for refusing them outside Markdown.
    pub(crate) fn first_set(self) -> Option<&'static str> {
        let set = [
            self.highlight,
            self.superscript,
            self.fenced_divs,
            self.attributes,
            self.inline_footnotes,
            self.abbreviations != Abbreviations::Auto,
        ];
        Self::NAMES
            .into_iter()
            .zip(set)
            .find_map(|(name, on)| on.then_some(name))
    }

    /// Whether `{...}`, `[...]{...}` or `^[...]` need the comrak tree pass.
    pub(crate) const fn carries(self) -> bool {
        self.attributes || self.inline_footnotes
    }
}

/// The options of [`crate::api::import_document`] (C2-M-066, C2-M-082). The input format
/// defaults to HTML, and `from` selects Markdown, GFM, or Djot.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent import options
#[non_exhaustive]
pub struct ImportOptions {
    /// The format of the input document.
    pub from: ImportFormat,
    /// Keeps comments and raw elements as raw nodes (C2-M-065, C2-M-066).
    pub raw_html: bool,
    /// Makes every loss of the import an error (C2-M-082, C2-H-130).
    pub strict_losses: bool,
    /// The editor adapter (C2-M-102).
    pub adapter: ImportAdapter,
    /// Imports a table whose cells hold blocks as a list table (C2-M-112). HTML only.
    pub list_table: bool,
    /// Optional HTML text-alignment classes (C2-M-121).
    pub alignment_classes: crate::import::AlignmentClasses,
    /// Reads dollar math with the 0.1 rules (carve#7155). Markdown and GFM only.
    pub math: bool,
    /// The `labels` map the HTML was rendered with (C2-M-101): a tabs or
    /// code-group name the render generated from one is not imported as an
    /// authored name; `None` reads the defaults (C2-H-125). HTML only.
    pub labels: Option<crate::labels::Labels>,
    /// Render-loss codes omitted from the import record (C2-H-204).
    pub allow_losses: Vec<crate::api::DiagnosticCode>,
    /// Maximum loss entries retained in the import record (C2-H-205).
    pub max_losses: usize,
    /// Maximum imported HTML node count (C2-M-114).
    pub max_nodes: Option<usize>,
    /// Maximum imported HTML element depth.
    pub max_depth: Option<usize>,
    /// The 0.1 Markdown dialect switches. Markdown and GFM only.
    pub dialect: MarkdownDialect,
    /// The published id of each heading in document order (carve#7116); an id
    /// the renderer would not generate becomes the heading's authored id.
    /// Markdown and GFM only.
    pub preserve_heading_ids: Option<Vec<String>>,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            from: ImportFormat::default(),
            raw_html: false,
            strict_losses: false,
            adapter: ImportAdapter::default(),
            list_table: false,
            alignment_classes: crate::import::AlignmentClasses::default(),
            math: false,
            labels: None,
            allow_losses: Vec::new(),
            max_losses: LossOptions::default().max_losses,
            max_nodes: None,
            max_depth: None,
            dialect: MarkdownDialect::default(),
            preserve_heading_ids: None,
        }
    }
}

impl ImportOptions {
    /// The default options for an input in `from`.
    #[cfg(carve_internal)]
    #[must_use]
    pub fn new(from: ImportFormat) -> Self {
        Self {
            from,
            ..Self::default()
        }
    }

    /// Reads an `importDocument` options object for the engine's own tests; not
    /// public API. `from` is required and names a format of [`ImportFormat`].
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a missing or unknown `from`, an unknown option or
    /// a value of the wrong type.
    #[cfg(carve_internal)]
    #[doc(hidden)]
    pub fn from_json(value: Option<&Value>) -> Result<Self, Error> {
        let Some(value) = value else {
            return Err(Error::option("from", "required"));
        };
        let Some(map) = value.as_object() else {
            return Err(Error::option("options", "the options are not an object"));
        };
        let mut out = Self::default();
        for (name, v) in map {
            out.read_json_field(name, v)?;
        }
        if !map.contains_key("from") {
            return Err(Error::option("from", "required"));
        }
        if out.from == ImportFormat::Bbcode {
            for name in [
                "rawHtml",
                "adapter",
                "listTable",
                "labels",
                "math",
                "alignmentClasses",
            ] {
                if map.contains_key(name) {
                    return Err(Error::option(name, "HTML or Markdown only"));
                }
            }
        }
        out.check_budget_format(out.from)?;
        Ok(out)
    }

    #[cfg(carve_internal)]
    fn read_json_field(&mut self, name: &str, value: &Value) -> Result<(), Error> {
        match name {
            "from" | "adapter" => self.read_enum_field(
                name,
                value
                    .as_str()
                    .ok_or_else(|| Error::option(name, "not a string"))?,
            )?,
            "rawHtml" | "strictLosses" | "listTable" | "math" | "highlight" | "superscript"
            | "fencedDivs" | "attributes" | "inlineFootnotes" | "abbreviations" => {
                self.read_switch(
                    name,
                    value
                        .as_bool()
                        .ok_or_else(|| Error::option(name, "not a boolean"))?,
                );
            }
            "labels" => self.labels = Some(labels_from_json(value)?),
            "alignmentClasses" => {
                self.alignment_classes = crate::import::AlignmentClasses::from_pairs(
                    super::super::options::string_map(name, value)?,
                )?;
            }
            "allowLosses" => self.allow_losses = super::super::options::loss_codes(value)?,
            "maxLosses" | "maxNodes" | "maxDepth" => self.read_count(name, value)?,
            _ => return Err(Error::unknown_option(name, "unknown option")),
        }
        Ok(())
    }

    #[cfg(carve_internal)]
    fn read_enum_field(&mut self, name: &str, value: &str) -> Result<(), Error> {
        if name == "from" {
            self.from = ImportFormat::from_name(value)
                .ok_or_else(|| Error::option(name, format!("unknown value \"{value}\"")))?;
        } else {
            self.adapter = value
                .parse::<ImportAdapter>()
                .ok()
                .ok_or_else(|| Error::option(name, format!("unknown value {value}")))?;
        }
        Ok(())
    }

    #[cfg(carve_internal)]
    fn read_switch(&mut self, name: &str, on: bool) {
        if !self.dialect.set(name, on) {
            *self.switch(name) = on;
        }
    }

    #[cfg(carve_internal)]
    fn read_count(&mut self, name: &str, value: &Value) -> Result<(), Error> {
        let count = value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| Error::option(name, "the value is not a count"))?;
        match name {
            "maxLosses" => self.max_losses = count,
            "maxNodes" => self.max_nodes = Some(count),
            _ => self.max_depth = Some(count),
        }
        Ok(())
    }

    pub(super) fn check_budget_format(&self, format: ImportFormat) -> Result<(), Error> {
        if !matches!(format, ImportFormat::Markdown | ImportFormat::Gfm)
            && let Some(name) = self.dialect.first_set()
        {
            return Err(Error::option(name, "Markdown or GFM only"));
        }
        if format == ImportFormat::Html {
            return Ok(());
        }
        if !self.alignment_classes.is_empty() {
            return Err(Error::option("alignmentClasses", "HTML only"));
        }
        if self.max_nodes.is_some() {
            return Err(Error::option("maxNodes", "HTML only"));
        }
        if self.max_depth.is_some() {
            return Err(Error::option("maxDepth", "HTML only"));
        }
        Ok(())
    }

    pub(super) fn limits(&self) -> LossOptions {
        LossOptions {
            allow_losses: self.allow_losses.clone(),
            max_losses: self.max_losses,
        }
    }

    pub(super) fn budget(&self) -> ImportBudget {
        ImportBudget {
            max_nodes: self.max_nodes,
            max_depth: self.max_depth,
        }
    }

    #[cfg(carve_internal)]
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
pub(super) fn djot_line_ends(input: &str, format: ImportFormat) -> std::borrow::Cow<'_, str> {
    if format == ImportFormat::Djot && input.contains('\r') {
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

#[cfg(carve_internal)]
fn labels_from_json(v: &Value) -> Result<crate::labels::Labels, Error> {
    let Some(map) = v.as_object() else {
        return Err(Error::option("labels", "not an object"));
    };
    let mut labels = crate::labels::Labels::default();
    for (k, text) in map {
        let text = text
            .as_str()
            .ok_or_else(|| Error::option("labels", format!("{k} is not a string")))?;
        // C2-H-125: a key that is no core key and no qualified extension name is refused.
        labels.set(k, text)?;
    }
    Ok(labels)
}

/// `allowLosses` and `maxLosses` as the importer reads them (C2-H-204,
/// C2-H-205).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LossOptions {
    /// Loss codes left out of the record; they count for neither
    /// `strict_losses` nor `max_losses`.
    pub(crate) allow_losses: Vec<crate::api::DiagnosticCode>,
    /// The number of losses the record keeps, 100 by default.
    pub(crate) max_losses: usize,
}

impl Default for LossOptions {
    fn default() -> Self {
        Self {
            allow_losses: Vec::new(),
            max_losses: crate::options::RenderOptions::default().max_losses,
        }
    }
}

/// The caller budgets of an HTML import: `maxNodes` (C2-M-114) and
/// `maxDepth` (carve-js#5846). An element of the body's top level stands at
/// depth 1; `html`, `head` and `body` do not count, and text and comments are
/// leaves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ImportBudget {
    /// The maximum imported HTML node count.
    pub(crate) max_nodes: Option<usize>,
    /// The maximum imported HTML nesting depth.
    pub(crate) max_depth: Option<usize>,
}
