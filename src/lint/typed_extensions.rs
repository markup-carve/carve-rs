//! Typed standard extension names for lint options.

use super::LintOptions;
use crate::api::{Error, LintExtension, StandardExtension};

impl LintOptions {
    /// Sets the standard extensions by their catalog variants.
    #[must_use]
    pub fn with_standard_extensions(
        mut self,
        names: impl IntoIterator<Item = StandardExtension>,
    ) -> Self {
        self.extensions = names.into_iter().map(LintExtension::from).collect();
        self
    }

    /// Returns the configured standard extension variants.
    ///
    /// # Errors
    /// A host-registered extension has no standard catalog variant.
    pub fn standard_extensions(&self) -> Result<Vec<StandardExtension>, Error> {
        self.extensions
            .iter()
            .map(|name| name.as_str().parse())
            .collect()
    }
}
