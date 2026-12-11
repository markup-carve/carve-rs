//! Typed standard extension names for lint options.

use super::LintOptions;
use crate::api::{Error, StandardExtension};

impl LintOptions {
    /// Sets the standard extensions by their catalog variants.
    #[must_use]
    pub fn with_standard_extensions(
        mut self,
        names: impl IntoIterator<Item = StandardExtension>,
    ) -> Self {
        self.extensions = names.into_iter().map(|name| name.to_string()).collect();
        self
    }

    /// The catalog variants of the configured standard extensions.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for an unrecognized name supplied through the string field.
    pub fn standard_extensions(&self) -> Result<Vec<StandardExtension>, Error> {
        self.extensions.iter().map(|name| name.parse()).collect()
    }
}
