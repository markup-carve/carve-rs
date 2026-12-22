//! Settings consumed by each JSON writer, including the table preservation calls.

use super::catalog::{self, Stage, WriterKey};
use crate::api::{Error, PreservationTarget, StandardExtension};
use crate::export::Target;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteMode {
    Write,
    WithDiagnostics,
}

#[derive(Clone, Copy)]
pub(crate) enum WriterOperation {
    Write(WriteMode),
    Table(TableOperation),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableOperation {
    Assess,
    RenderSource,
    RenderTree,
}

impl WriterOperation {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Write(WriteMode::Write) => "write",
            Self::Write(WriteMode::WithDiagnostics) => "writeWithDiagnostics",
            Self::Table(TableOperation::Assess) => "assessTablePreservation",
            Self::Table(TableOperation::RenderSource | TableOperation::RenderTree) => {
                "renderWithTablePreservation"
            }
        }
    }

    pub(super) const fn input(self) -> Stage {
        match self {
            Self::Table(TableOperation::RenderSource) => Stage::Parse,
            Self::Table(TableOperation::Assess | TableOperation::RenderTree) | Self::Write(_) => {
                Stage::Tree
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum WriterTarget {
    #[default]
    Carve,
    Html,
    Export(Target),
}

impl From<PreservationTarget> for WriterTarget {
    fn from(target: PreservationTarget) -> Self {
        target.export_kind().map_or(Self::Html, Self::Export)
    }
}

impl WriterTarget {
    pub(crate) fn named(name: &str) -> Result<Self, Error> {
        if name == "carve" {
            return Ok(Self::Carve);
        }
        PreservationTarget::from_name(name).map(Self::from).ok_or_else(|| {
            Error::option("target", format!(
                "unknown writer target \"{name}\"; known targets: ansi, carve, html, markdown, plain"
            ))
        })
    }

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Carve => "carve",
            Self::Html => "html",
            Self::Export(target) => target.as_str(),
        }
    }

    pub(super) fn validate<'a>(
        self,
        names: impl Iterator<Item = &'a String>,
        input: Stage,
    ) -> Result<(), Error> {
        for name in names {
            if catalog::lookup(name).is_some_and(|row| !self.reads(row.key, input)) {
                return Err(Error::unread_option(
                    name,
                    format!("the {} writer does not read it", self.name()),
                ));
            }
        }
        Ok(())
    }

    fn reads(self, key: WriterKey, input: Stage) -> bool {
        match key {
            WriterKey::Includes => input == Stage::Parse,
            WriterKey::Extensions => true,
            WriterKey::AlignTables => self == Self::Carve,
            WriterKey::HeadingShift | WriterKey::Social | WriterKey::Roundtrip => {
                self == Self::Export(Target::Markdown)
            }
            WriterKey::Renderers
            | WriterKey::SmartTypography
            | WriterKey::StrictLosses
            | WriterKey::UrlPolicy
            | WriterKey::Profile
            | WriterKey::MaxLosses => self != Self::Carve,
            WriterKey::Other => false,
        }
    }
}

impl super::CallOptions {
    pub(crate) fn export_options(&self) -> crate::export::ExportOptions {
        let mut export = crate::export::ExportOptions::from_render(&self.options);
        if let Some(limit) = self.export_limit {
            export.max_losses = limit;
        }
        export
    }

    pub(super) fn check_export_renderers(&self, supplied: bool) -> Result<(), Error> {
        // C2-X-075 supplies export quote glyphs. HTML callbacks do not run on exports.
        if supplied
            && !matches!(self.renderers.as_slice(), [name] if matches!(StandardExtension::try_from(name), Ok(StandardExtension::SmartQuotes)))
        {
            return Err(Error::unread_option(
                "renderers",
                "exports only read smart quote settings",
            ));
        }
        Ok(())
    }
}
