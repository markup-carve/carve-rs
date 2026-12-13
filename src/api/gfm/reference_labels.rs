//! GFM reference identifier matching as micromark reads it.

/// Micromark normalizes identifiers through lowercase then uppercase;
/// the importer lowercases the result to compare them. This also maps
/// dotless i to ASCII i, unlike Unicode default case folding.
pub(super) fn reference_fold(label: &str) -> String {
    if label.is_ascii() {
        label.to_ascii_lowercase()
    } else {
        label.to_lowercase().to_uppercase().to_lowercase()
    }
}
