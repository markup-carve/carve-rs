//! The last steps of a write with a loss: the rows of the tables, live texts and stray code spans.

use super::Settings;
use super::live_text::without_live_text;
use super::stray_code::{EscapedCode, Written, lost_texts, without_stray_code};
use super::table_repair::{needs_repair, repair_tables};
use crate::view::V;

/// `first`, a write of `doc`, with what a loss kept from reading back: the rows of its tables, and its texts. `again` is
/// that of [`without_stray_code`].
pub(crate) fn finish_losses(
    doc: V<'_>,
    settings: &Settings,
    first: Written,
    again: impl Fn(&EscapedCode) -> Option<Written>,
) -> Written {
    let escaped = |(source, entries): Written| {
        let source = without_live_text(doc, source, &entries);
        without_stray_code(doc, (source, entries), &again)
    };
    if !needs_repair(doc, settings, &first.1) {
        return escaped(first);
    }
    let repaired = repair_tables(doc, settings, first.clone());
    let lost = lost_texts(doc, &repaired);
    if lost == 0 {
        return repaired;
    }
    // The stand-ins of an escaped write hide a loss, so its tables are read once more.
    let second = repair_tables(doc, settings, escaped(first));
    if lost_texts(doc, &second) < lost {
        second
    } else {
        repaired
    }
}
