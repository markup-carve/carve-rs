//! Smart punctuation source and glyph validation (C2-A-098).

use super::{TreeError, reader};
use serde_json::Value;

pub(super) fn check_glyph(node: &Value, path: &str) -> Result<(), TreeError> {
    let kind = node["kind"].as_str().unwrap_or("");
    let glyph = node["glyph"].as_str().unwrap_or("");
    let source = node["source"].as_str().unwrap_or("");
    let expected = crate::tables::SMART_RUNS
        .iter()
        .find(|row| row.2 == kind)
        .map(|row| (crate::inline::canonical_arrow_source(kind).unwrap_or(row.0), row.3))
        .or_else(|| {
            crate::tables::SMART_QUOTES
                .iter()
                .find(|row| row.0 == kind)
                .map(|row| (row.1, row.2))
        })
        .or_else(|| {
            crate::tables::SMART_DASHES
                .iter()
                .find(|row| row.0 == kind)
                .map(|row| (row.1, row.2))
        });
    if expected
        .is_none_or(|(expected_source, expected_glyph)| source != expected_source || glyph != expected_glyph)
    {
        return Err(reader(
            path,
            "smart punctuation source or glyph differs from its kind",
        ));
    }
    Ok(())
}
