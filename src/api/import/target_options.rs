//! Input-format-specific options at the public import boundary.

use super::{ImportAdapter, ImportOptions, Imported, MarkdownDialect};
use crate::api::{DiagnosticCode, ImportFormat};
use crate::labels::Labels;

mod sealed {
    pub trait Sealed {}
}

#[cfg(carve_internal)]
impl sealed::Sealed for &ImportOptions {}

/// A format-specific import option set accepted by `import_document`.
pub trait ImportTargetOptions: sealed::Sealed {
    /// Runs the selected importer on a host.
    ///
    /// # Errors
    /// Returns the import or option error from the selected importer.
    #[doc(hidden)]
    fn import_with(
        self,
        host: &crate::api::Carve,
        input: &str,
    ) -> Result<Imported, crate::api::Error>;
}

#[cfg(carve_internal)]
impl ImportTargetOptions for &ImportOptions {
    fn import_with(
        self,
        host: &crate::api::Carve,
        input: &str,
    ) -> Result<Imported, crate::api::Error> {
        host.import_document_flat(input, self)
    }
}

/// Settings every importer reads.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CommonImportOptions {
    /// Refuses a lossy import.
    pub strict_losses: bool,
    /// Loss codes omitted from the report.
    pub allow_losses: Vec<DiagnosticCode>,
    /// Maximum loss entries retained.
    pub max_losses: usize,
}

impl Default for CommonImportOptions {
    fn default() -> Self {
        Self {
            strict_losses: false,
            allow_losses: Vec::new(),
            max_losses: ImportOptions::default().max_losses,
        }
    }
}

impl CommonImportOptions {
    fn into_flat(self, from: ImportFormat) -> ImportOptions {
        ImportOptions {
            from,
            strict_losses: self.strict_losses,
            allow_losses: self.allow_losses,
            max_losses: self.max_losses,
            ..ImportOptions::default()
        }
    }
}

/// Options read by the HTML importer.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct HtmlImportOptions {
    /// Shared import settings.
    pub common: CommonImportOptions,
    /// Preserve comments and raw elements.
    pub raw_html: bool,
    /// Editor adapter.
    pub adapter: ImportAdapter,
    /// Import block-valued tables as list tables.
    pub list_table: bool,
    /// Maps effective HTML text alignment to a class name.
    pub alignment_classes: crate::import::AlignmentClasses,
    /// Labels used to render the HTML.
    pub labels: Option<Labels>,
    /// Maximum HTML node count.
    pub max_nodes: Option<usize>,
    /// Maximum HTML element depth.
    pub max_depth: Option<usize>,
}

impl From<&HtmlImportOptions> for ImportOptions {
    fn from(options: &HtmlImportOptions) -> Self {
        let mut flat = options.common.clone().into_flat(ImportFormat::Html);
        flat.raw_html = options.raw_html;
        flat.adapter = options.adapter;
        flat.list_table = options.list_table;
        flat.alignment_classes = options.alignment_classes.clone();
        flat.labels.clone_from(&options.labels);
        flat.max_nodes = options.max_nodes;
        flat.max_depth = options.max_depth;
        flat
    }
}

/// Options read by the Markdown importer.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct MarkdownImportOptions {
    /// Shared import settings.
    pub common: CommonImportOptions,
    /// Read dollar-delimited math.
    pub math: bool,
    /// Dialect switches.
    pub dialect: MarkdownDialect,
    /// Published heading IDs in document order.
    pub preserve_heading_ids: Option<Vec<String>>,
}

impl MarkdownImportOptions {
    fn flat_for(&self, from: ImportFormat) -> ImportOptions {
        let mut flat = self.common.clone().into_flat(from);
        flat.math = self.math;
        flat.dialect = self.dialect;
        flat.preserve_heading_ids
            .clone_from(&self.preserve_heading_ids);
        flat
    }
}

impl From<&MarkdownImportOptions> for ImportOptions {
    fn from(options: &MarkdownImportOptions) -> Self {
        options.flat_for(ImportFormat::Markdown)
    }
}

/// Options read by the GFM importer.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct GfmImportOptions {
    /// Markdown-family settings.
    pub markdown: MarkdownImportOptions,
}

impl From<&GfmImportOptions> for ImportOptions {
    fn from(options: &GfmImportOptions) -> Self {
        options.markdown.flat_for(ImportFormat::Gfm)
    }
}

/// Options read by the Djot importer.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct DjotImportOptions {
    /// Shared import settings.
    pub common: CommonImportOptions,
}

impl From<&DjotImportOptions> for ImportOptions {
    fn from(options: &DjotImportOptions) -> Self {
        options.common.clone().into_flat(ImportFormat::Djot)
    }
}

/// Options read by the `BBCode` importer.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct BbcodeImportOptions {
    /// Shared import settings.
    pub common: CommonImportOptions,
}

impl From<&BbcodeImportOptions> for ImportOptions {
    fn from(options: &BbcodeImportOptions) -> Self {
        options.common.clone().into_flat(ImportFormat::Bbcode)
    }
}

macro_rules! import_target_options {
    ($($kind:ty),+ $(,)?) => {
        $(impl sealed::Sealed for $kind {}
        impl sealed::Sealed for &$kind {}
        impl ImportTargetOptions for $kind {
            fn import_with(self, host: &crate::api::Carve, input: &str) -> Result<Imported, crate::api::Error> {
                host.import_document_flat(input, &ImportOptions::from(&self))
            }
        }
        impl ImportTargetOptions for &$kind {
            fn import_with(self, host: &crate::api::Carve, input: &str) -> Result<Imported, crate::api::Error> {
                host.import_document_flat(input, &ImportOptions::from(self))
            }
        })+
    };
}

import_target_options!(
    HtmlImportOptions,
    MarkdownImportOptions,
    GfmImportOptions,
    DjotImportOptions,
    BbcodeImportOptions
);
