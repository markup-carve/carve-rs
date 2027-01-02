//! carve#9015: a byte-order mark is no text of a Markdown file, so the import reads what stands behind it.

use super::super::{Entry, Error, ImportFormat};
use super::Imported;

const MARK: char = '\u{feff}';

/// The Markdown or GFM text behind the mark of `input`. A second mark is text, which comrak would skip as the first.
pub(super) fn text_behind(input: &str, format: ImportFormat) -> Option<&str> {
    matches!(format, ImportFormat::Markdown | ImportFormat::Gfm)
        .then(|| input.strip_prefix(MARK))?
        .filter(|text| !text.starts_with(MARK))
}

/// The result of an import of that text, whose ranges count the bytes of the mark.
pub(super) fn counted(result: Result<Imported, Error>) -> Result<Imported, Error> {
    match result {
        Ok(mut imported) => {
            shift(&mut imported.diagnostics);
            Ok(imported)
        }
        Err(Error::Render { mut diagnostics }) => {
            shift(&mut diagnostics);
            Err(Error::Render { diagnostics })
        }
        other => other,
    }
}

fn shift(entries: &mut [Entry]) {
    for range in entries.iter_mut().filter_map(|entry| entry.range.as_mut()) {
        range.start_offset += MARK.len_utf8();
        range.end_offset += MARK.len_utf8();
    }
}
