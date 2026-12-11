//! A typed diagnostic code with room for host-defined values.

use super::DiagnosticCode;
use serde::{Serialize, Serializer};
use std::fmt;

/// A pinned diagnostic code or a host-defined code.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecordCode {
    /// A code in one of the pinned diagnostic catalogs.
    Known(DiagnosticCode),
    /// A code supplied by a host or an extension.
    Other(String),
}

impl RecordCode {
    /// The code's unchanged wire spelling.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Known(code) => code.as_str(),
            Self::Other(code) => code,
        }
    }
}

impl From<DiagnosticCode> for RecordCode {
    fn from(code: DiagnosticCode) -> Self {
        Self::Known(code)
    }
}

impl From<&str> for RecordCode {
    fn from(code: &str) -> Self {
        DiagnosticCode::from_catalog(code)
            .map_or_else(|| Self::Other(code.to_string()), Self::Known)
    }
}

impl From<String> for RecordCode {
    fn from(code: String) -> Self {
        DiagnosticCode::from_catalog(&code).map_or_else(|| Self::Other(code), Self::Known)
    }
}

impl AsRef<str> for RecordCode {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for RecordCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for RecordCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for RecordCode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

impl PartialEq<&str> for RecordCode {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<String> for RecordCode {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other
    }
}
