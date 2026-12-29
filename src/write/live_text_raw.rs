//! A source that is text throughout: no construct in it belongs to the tree, so none has to be told from an equal one.
//! And the references of copied sources, which take the definitions of the tree.

use super::{Constructs, CopiedSource, Expected, Mark, Range, Reading, Unwatched, read};
use crate::chars::{ByteSet, fold_label};
use crate::view::V;
use crate::write::copied_links::Origins;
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

/// The references that the sources `copied` give in `source`, the write of `doc`. Read apart from the definitions of the
/// tree, whose keys are `link_keys`, they give none, and what stands beside a label can take it.
pub(super) fn copied_references(
    doc: V<'_>,
    source: &str,
    copied: &[CopiedSource],
    link_keys: &HashSet<String>,
) -> Option<Constructs> {
    let has_label = |copied: &&CopiedSource| {
        copied.is_inline && !definitions(&copied.text, link_keys).is_empty()
    };
    let labeled = copied.iter().filter(has_label);
    let labeled: HashSet<&str> = labeled.map(|copied| copied.text.as_str()).collect();
    if labeled.is_empty() {
        return None;
    }
    let origins = Origins::of(doc, &labeled, source);
    let mut read = read(source, &[], &mut Unwatched)?;
    let is_copied = |range: Option<Range>| range.is_some_and(|r| origins.gives_reference(r));
    (read.found).retain(|c| c.is_reference() && is_copied(c.range));
    Some(read)
}
