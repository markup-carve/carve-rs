//! carve#7777: a move by one side that separates the anchors of the other side's insertion (C2-T-064).

use carve::api::{self, MergeResult, ParseOptions};

fn blocks(names: &str) -> String {
    format!("{}\n", names.split(' ').collect::<Vec<_>>().join("\n\n"))
}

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

fn conflict_paths(result: MergeResult) -> Vec<String> {
    let MergeResult::Conflicted(conflicts) = result else {
        panic!("should conflict: {result:?}")
    };
    for conflict in &conflicts {
        assert_eq!(
            serde_json::to_string(&conflict.reason).unwrap(),
            "\"concurrent-sequence-edit\""
        );
    }
    conflicts
        .into_iter()
        .map(|conflict| conflict.path)
        .collect()
}

#[test]
fn a_move_across_an_insertion_gap_conflicts_at_the_gap() {
    for (base, ours, theirs, paths) in [
        ("A B C", "C A B", "A B X C", vec!["/children/2"]),
        ("A B C", "A B X C", "C A B", vec!["/children/2"]),
        ("A B C", "B C A", "X A B C", vec!["/children/0"]),
        ("A B C", "C A B", "A B C X", vec!["/children/3"]),
        ("A B C D", "A B D C", "A B X C D", vec!["/children/2"]),
        ("A B C D", "A B X C D", "B A C D", vec!["/children/2"]),
        ("A B", "X A Y B", "B A", vec!["/children/0", "/children/1"]),
    ] {
        let result = merge(&blocks(base), &blocks(ours), &blocks(theirs));
        assert_eq!(conflict_paths(result), paths, "{base} / {ours} / {theirs}");
    }
}

#[test]
fn list_items_follow_the_same_anchors() {
    let result = merge("- A\n- B\n- C\n", "- C\n- A\n- B\n", "- A\n- B\n- X\n- C\n");
    assert_eq!(conflict_paths(result), ["/children/0/children/2"]);
}

#[test]
fn a_move_that_keeps_both_anchors_merges() {
    let writer = api::Carve::default();
    for (base, ours, theirs, expected) in [
        ("A B C D", "D A B C", "A B X C D", "D A B X C"),
        ("A B C", "B A C", "B A X C", "B A X C"),
        ("A B C", "A C", "A B X C", "A X C"),
        ("A B C", "C A B", "C Y A B", "C Y A B"),
    ] {
        let MergeResult::Merged(tree) = merge(&blocks(base), &blocks(ours), &blocks(theirs)) else {
            panic!("{base} / {ours} / {theirs} should merge")
        };
        assert_eq!(
            writer.write(&tree, &api::WriteOptions::default()).unwrap(),
            blocks(expected),
            "{base} / {ours} / {theirs}"
        );
    }
}
