//! A source that is text throughout: no construct in it belongs to the tree, so none has to be told from an equal one.

use super::{Constructs, Expected, Mark, Reading, Unwatched, read};
use crate::chars::{ByteSet, fold_label};
use std::collections::{BTreeSet, HashSet};
use std::fmt::Write;

/// The target of the definitions that the source is read with. A text that spells it too can stay a link.
const TARGET: &str = "x:defined-beside-raw-text";

/// ASCII punctuation that can start a construct, but for the backticks: those are escaped by then.
static MARKS: ByteSet = ByteSet::new(b"!\"#$%&'()*+-/", b":<=>?@[]^_{|}~", None);

/// `source` with a backslash at each construct that it gives. `link_keys` are the keys of the link definitions beside
/// it.
pub(in crate::write) fn all_text(source: String, link_keys: &HashSet<String>) -> String {
    // The fence lines around it are escaped.
    let value = source.split_once('\n').map_or("", |(_, value)| value);
    if MARKS.find(value.as_bytes()).is_none() {
        return source;
    }
    let definitions = definitions(&source, link_keys);
    let mut expected = Expected::default();
    if let Some(found) = read(&definitions, &[], &mut Unwatched) {
        expected.add(found);
    }
    expected
        .marks
        .extend([Mark::DivFence, Mark::Footnote, Mark::CodeFenceInText]);
    let Some(first) = Reading::of(format!("{source}{definitions}"), &expected) else {
        return source;
    };
    let repaired = first.repaired(&expected).source;
    match repaired.strip_suffix(definitions.as_str()) {
        Some(text) => text.to_string(),
        None => source,
    }
}

/// A definition for each label in `source` that is one of `link_keys`: `[r]` alone is a link only beside its definition.
fn definitions(source: &str, link_keys: &HashSet<String>) -> String {
    let mut definitions = String::new();
    if link_keys.is_empty() {
        return definitions;
    }
    let labels = source.split('[').skip(1).filter_map(|rest| {
        let (label, _) = rest.split_once(']')?;
        Some(fold_label(label))
    });
    let labels: BTreeSet<String> = labels.filter(|label| link_keys.contains(label)).collect();
    for label in labels {
        let _ = write!(definitions, "\n\n[{label}]: {TARGET}");
    }
    definitions
}

/// The definitions for the labels in a citation that has a backslash in front, or nothing for any other `source`. Without
/// the backslash its brackets take in what stands beside them, and the label can give no reference.
pub(super) fn inner_definitions(source: &str, link_keys: &HashSet<String>) -> String {
    if source.contains("\\[") {
        definitions(source, link_keys)
    } else {
        String::new()
    }
}

/// Leaves in `found` what stands in the first `length` bytes, less a reference at their end: what follows can change it.
pub(super) fn keep_inner(found: &mut Constructs, length: usize) {
    (found.found).retain(|c| {
        c.range
            .is_none_or(|(start, end)| start < length && (end < length || !c.is_reference()))
    });
}
