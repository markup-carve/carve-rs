//! The last steps of a write with a loss: the rows of the tables, live texts and stray code spans.

use super::Settings;
use super::live_text::without_live_text;
use super::stray_code::{EscapedCode, Written, lost_texts, other_losses, without_stray_code};
use super::table_repair::{needs_repair, repair_tables};
use crate::api::Entry;
use crate::view::V;

/// `first`, a write of `doc`, with what a loss kept from reading back: the rows of its tables, and its texts. `again` is
/// that of [`without_stray_code`].
pub(crate) fn finish_losses(
    doc: V<'_>,
    settings: &Settings,
    first: Written,
    again: impl Fn(&EscapedCode) -> Option<Written>,
) -> Written {
    if !needs_repair(doc, settings, &first.1) {
        let source = without_live_text(doc, first.0, &first.1);
        return without_stray_code(doc, (source, first.1), again);
    }
    let repaired = repair_tables(doc, settings, first.clone());
    let lost = lost_texts(doc, &repaired);
    if lost == 0 {
        return repaired;
    }
    // The stand-ins of an escaped write hide a loss, so its tables are read once more.
    let escaped = escaped_with(doc, first, &repaired.1, again);
    let second = repair_tables(doc, settings, escaped);
    let keeps_nodes = other_losses(&second.1) <= other_losses(&repaired.1);
    if keeps_nodes && lost_texts(doc, &second) < lost {
        second
    } else {
        repaired
    }
}

/// `first` with escapes for its live texts and stray code spans. A span can join two cells, and only `found`, the reports
/// of the repair, names those.
fn escaped_with(
    doc: V<'_>,
    (source, entries): Written,
    found: &[Entry],
    again: impl Fn(&EscapedCode) -> Option<Written>,
) -> Written {
    let source = without_live_text(doc, source, &entries);
    let all = entries.iter().chain(found).cloned().collect();
    let escaped = without_stray_code(doc, (source.clone(), all), again);
    if escaped.0 == source {
        (source, entries)
    } else {
        escaped
    }
}
