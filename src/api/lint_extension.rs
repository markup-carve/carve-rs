//! Names of extensions that contribute facts to lint.

use super::{Error, StandardExtension};
use std::str::FromStr;

/// A catalog extension or a host-registered extension.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LintExtension {
    /// An extension from the pinned standard catalog.
    Standard(StandardExtension),
    /// An extension registered by the host, outside the standard catalog.
    Registered(String),
}

impl LintExtension {
    /// The qualified extension name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Standard(name) => name.as_str(),
            Self::Registered(name) => name,
        }
    }
}

impl From<StandardExtension> for LintExtension {
    fn from(name: StandardExtension) -> Self {
        Self::Standard(name)
    }
}

impl FromStr for LintExtension {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        if name.is_empty() {
            return Err(Error::option("extensions", "extension name is empty"));
        }
        Ok(name
            .parse::<StandardExtension>()
            .map_or_else(|_| Self::Registered(name.to_owned()), Self::Standard))
    }
}

impl std::fmt::Display for LintExtension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
