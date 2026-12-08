//! The import of one document of a directory migration (the command line).

use super::{Error, ImportOptions, Imported, LossOptions};

#[cfg(carve_internal)]
mod destinations;
#[cfg(carve_internal)]
pub use destinations::try_migrate_markdown_for_directory_with_destinations;

/// Import one GFM document for a directory migration. Link destinations are
/// checked after the entire output tree has been built.
///
/// # Errors
///
/// Returns an import or writer error if the document cannot be converted.
pub fn try_migrate_markdown_for_directory(source: &str) -> Result<Imported, Error> {
    let opts = ImportOptions {
        from: super::super::ImportFormat::Gfm,
        ..ImportOptions::default()
    };
    super::super::Carve::new().import_from_with(source, &opts, &LossOptions::default(), false, None)
}
