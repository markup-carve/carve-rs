//! A source that is text throughout: no construct in it belongs to the tree, so none has to be told from an equal one.

use super::copied::groups;
use super::{Constructs, Expected, Mark, Range, Reading, Unwatched, read};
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

/// The shortcut references in the closed groups of `source` that have a backslash in front, as the writer puts it at a
/// citation. They read as nothing without the definitions, whose keys are `link_keys`. The `]` behind them stays, while
/// what stands beside another label can take it.
pub(super) fn inner_shortcuts(source: &str, link_keys: &HashSet<String>) -> Option<Constructs> {
    let groups: Vec<Range> = escaped_groups(source).collect();
    let inner = groups
        .iter()
        .filter_map(|(start, end)| source.get(*start..*end));
    let definitions = definitions(&inner.collect::<String>(), link_keys);
    if definitions.is_empty() {
        return None;
    }
    let is_inner = |(from, to): Range| {
        let at = groups.partition_point(|(start, _)| *start < from);
        let group = at.checked_sub(1).and_then(|at| groups.get(at));
        let is_shortcut = || {
            source
                .get(from..to)
                .is_some_and(|text| !text.contains("]["))
        };
        group.is_some_and(|(_, end)| to < *end) && is_shortcut()
    };
    let mut read = read(&format!("{source}{definitions}"), &[], &mut Unwatched)?;
    (read.found).retain(|c| c.is_reference() && c.range.is_some_and(is_inner));
    Some(read)
}

fn escaped_groups(source: &str) -> impl Iterator<Item = Range> + '_ {
    let groups = groups(source)
        .into_iter()
        .map(|group| (group.start, group.end));
    groups.filter(|(start, _)| source.as_bytes().get(*start) == Some(&b'\\'))
}
