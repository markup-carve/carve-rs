//! Settings consumed by each JSON writer, including the table preservation calls.

use crate::api::{Error, PreservationTarget};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriterTarget {
    Carve,
    Output(PreservationTarget),
}

impl WriterTarget {
    pub(crate) fn named(name: &str) -> Result<Self, Error> {
        if name == "carve" {
            return Ok(Self::Carve);
        }
        PreservationTarget::from_name(name).map(Self::Output).ok_or_else(|| {
            Error::option("target", format!(
                "unknown writer target \"{name}\"; known targets: ansi, carve, html, markdown, plain"
            ))
        })
    }

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Carve => "carve",
            Self::Output(target) => target.name(),
        }
    }

    pub(super) fn reads(self, name: &str, parses: bool) -> bool {
        match name {
            "includes" => parses,
            "extensions" => true,
            "alignTables" => self == Self::Carve,
            "headingShift" | "social" | "roundtrip" => {
                self == Self::Output(PreservationTarget::Markdown)
            }
            "smartTypography" | "strictLosses" | "urlPolicy" | "profile" | "maxLosses"
            | "renderers" => self != Self::Carve,
            _ => false,
        }
    }
}
