//! Settings consumed by each JSON writer, including the table preservation calls.

use crate::api::{Error, PreservationTarget};
use crate::export::Target;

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
        parses: bool,
    ) -> Result<(), Error> {
        for name in names {
            if !self.reads(name, parses)
                && super::option_rows()
                    .iter()
                    .any(|row| row["name"] == name.as_str())
            {
                return Err(Error::unread_option(
                    name,
                    format!("the {} writer does not read it", self.name()),
                ));
            }
        }
        Ok(())
    }

    fn reads(self, name: &str, parses: bool) -> bool {
        match name {
            "includes" => parses,
            "extensions" => true,
            "renderers" => self != Self::Carve,
            "alignTables" => self == Self::Carve,
            "headingShift" | "social" | "roundtrip" => self == Self::Export(Target::Markdown),
            "smartTypography" | "strictLosses" | "urlPolicy" | "profile" | "maxLosses" => {
                self != Self::Carve
            }
            _ => false,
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
        if supplied && !matches!(self.renderers.as_slice(), [name] if name == "carve.smartQuotes") {
            return Err(Error::unread_option(
                "renderers",
                "exports only read smart quote settings",
            ));
        }
        Ok(())
    }
}
