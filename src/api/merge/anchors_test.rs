//! The lists that the decisions of a merge know by their address.

use super::super::{Merger, Value};
use super::{Anchors, key};
use std::collections::HashSet;

fn lists(node: &Value, found: &mut HashSet<usize>) {
    if let Some(items) = node.as_array() {
        found.insert(key(items));
        for item in items {
            lists(item, found);
        }
    } else if let Some(fields) = node.as_object() {
        for field in fields.values() {
            lists(field, found);
        }
    }
}

fn tree(source: &str) -> Value {
    crate::api::parse(source, &crate::api::ParseOptions::default())
        .and_then(|tree| super::super::semantic(&tree))
        .unwrap_or_default()
}

/// carve-rs#6300: a list of a retry is a copy that is freed, so no decision may keep its address.
#[test]
fn a_decision_is_kept_only_for_lists_of_the_documents() {
    // Both sides edit the emphasis, so the list around it is tried again; the side without a break is aligned.
    let base = "a\nb *x\ny* c\nd";
    let (flat, wrapped) = ("a b *x Z* c d", "a\nb *x\nQ* c\nd");
    for sources in [[base, flat, wrapped], [base, wrapped, flat]] {
        let written = sources.map(tree);
        // The git driver joins the lines of a paragraph.
        let trees = sources.map(|source| tree(&source.replace('\n', " ")));
        let mut merger = Merger {
            anchors: Some(Anchors::new(trees.each_ref(), &written)),
            conflicts: Vec::new(),
        };
        let [base, ours, theirs] = trees.each_ref().map(Some);
        merger.value(base, ours, theirs, "");
        let mut alive = HashSet::new();
        for node in trees.iter().chain(&written) {
            lists(node, &mut alive);
        }
        let decided = merger.anchors.iter().flat_map(|index| {
            // A retry has copied a container.
            assert!(index.containers.is_some(), "{sources:?}");
            index.decisions.keys().flatten()
        });
        for list in decided {
            assert!(alive.contains(list), "{sources:?}");
        }
    }
}

/// The lists of a nest are decided once each, also where every level is tried again.
#[test]
fn the_decisions_of_a_nest_grow_with_its_depth() {
    let decisions = |depth: usize| {
        let nest = |text: &str| {
            (0..depth).fold(text.to_owned(), |inner, _| {
                format!("a\nb [{inner}]{{.x}} c\nd")
            })
        };
        let sources = [nest("x\ny"), nest("x\nZ").replace('\n', " "), nest("x\nQ")];
        let written = sources.each_ref().map(|source| tree(source));
        let trees = sources.map(|source| tree(&source.replace('\n', " ")));
        let mut merger = Merger {
            anchors: Some(Anchors::new(trees.each_ref(), &written)),
            conflicts: Vec::new(),
        };
        let [base, ours, theirs] = trees.each_ref().map(Some);
        merger.value(base, ours, theirs, "");
        merger.anchors.map_or(0, |index| index.decisions.len())
    };
    assert!(decisions(4) > 0);
    assert!(
        decisions(8) <= 2 * decisions(4) + 2,
        "{} {}",
        decisions(4),
        decisions(8)
    );
}
