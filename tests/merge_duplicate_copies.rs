//! C2-T-064: a revision that holds more copies of an id-less base sibling than the base makes the pairing a guess.

use carve::api::{self, MergeResult, ParseOptions};

fn merge(base: &str, ours: &str, theirs: &str) -> MergeResult {
    let parse = |source: &str| api::parse(source, &ParseOptions::default()).unwrap();
    api::merge_tree(
        &parse(base),
        &parse(ours),
        &parse(theirs),
        &api::TreeReadOptions::default(),
    )
    .unwrap()
}

fn assert_sequence_conflict(base: &str, ours: &str, theirs: &str) {
    let result = merge(base, ours, theirs);
    let MergeResult::Conflicted(conflicts) = &result else {
        panic!("{base:?} / {ours:?} / {theirs:?} should conflict: {result:?}")
    };
    assert!(
        conflicts.iter().any(|conflict| conflict.path == "/children"
            && serde_json::to_string(&conflict.reason).unwrap() == "\"concurrent-sequence-edit\""),
        "{conflicts:?}"
    );
}

#[test]
fn extra_copy_of_a_moved_neighbor_conflicts() {
    assert_sequence_conflict("%% c\n\na\n", "a\n\na\n\n%% c\n", "# H\n\na\n");
}

#[test]
fn extra_copy_on_either_side_conflicts_when_both_change() {
    assert_sequence_conflict("a\n\nb\n", "a\n\na\n\nb\n", "a\n\nc\n");
    assert_sequence_conflict("a\n\nb\n", "a\n\nc\n", "a\n\nb\n\nb\n");
}

#[test]
fn one_sided_extra_copy_still_merges() {
    let result = merge("a\n\nb\n", "a\n\na\n\nb\n", "a\n\nb\n");
    assert!(matches!(result, MergeResult::Merged(_)), "{result:?}");
}
