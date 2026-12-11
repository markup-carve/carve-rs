//! Names accepted by the built-in Carve writer.

use super::{Error, StandardExtension};
use std::str::FromStr;

/// A standard bundle or child extension accepted by the Carve writer.
/// Child names have no standalone bundle for [`super::Carve::enable_standard`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WriterExtension {
    /// A standard bundle from the pinned catalog.
    Standard(StandardExtension),
    /// The `carve.tab` child of `carve.tabs`.
    Tab,
}

impl WriterExtension {
    /// The qualified extension name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Standard(name) => name.as_str(),
            Self::Tab => "carve.tab",
        }
    }
}

impl From<StandardExtension> for WriterExtension {
    fn from(name: StandardExtension) -> Self {
        Self::Standard(name)
    }
}

impl AsRef<str> for WriterExtension {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for WriterExtension {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "carve.tab" => Ok(Self::Tab),
            _ => name.parse::<StandardExtension>().map(Self::Standard),
        }
    }
}

impl std::fmt::Display for WriterExtension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
