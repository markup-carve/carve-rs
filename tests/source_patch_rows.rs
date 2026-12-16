//! C2-T-067 and CC-3158, including the two row expansions of carve#8260.
use carve::api::{self, ParseOptions, SourcePatchResult, SourceSnapshot, TreeReadOptions};

fn patch(source: &str, desired: &str) -> String {
    let options = ParseOptions::default();
    let snapshot = SourceSnapshot::parse(source, &options).expect("snapshot");
    let target = api::parse(desired, &options).expect("target");
    let SourcePatchResult::Ready { patch, .. } =
        api::create_source_patch(&snapshot, &target, &TreeReadOptions::default()).expect("plan")
    else {
        panic!("no safe patch for {source:?}");
    };
    api::apply_source_patch(source, &patch).expect("apply")
}

#[test]
fn empty_cell_preserves_compact_neighbors() {
    assert_eq!(
        patch("|a|\n|b|\n|c|\n", "|a|\n||\n|c|\n"),
        "|a|\n| |\n|c|\n"
    );
}

#[test]
fn continued_cell_keeps_its_comment() {
    let source = "|a|\n|d|\n%% note\n+ more |\n|e|\n";
    assert_eq!(
        patch(source, &source.replace('d', "z")),
        "|a|\n| z more |\n%% note\n|e|\n"
    );
}

#[test]
fn preserve_comment_separators_and_repeated_rows() {
    for comment in [" %% note", "\r\n%% first\r\n%% second"] {
        let source = format!("|α|b|\r\n|c|d|{comment}\r\n+ more | words |\r\n|α|b|");
        assert_eq!(
            patch(&source, &source.replace("d|", "*z*|")),
            format!("|α|b|\r\n| c more | *z* words |{comment}\r\n|α|b|")
        );
    }
}

#[test]
fn final_continuation_keeps_one_comment() {
    let source = "|a|b|\n|c|d| %% note\n+ more | words |\n";
    assert_eq!(
        patch(source, &source.replace("d|", "*z*|")),
        "|a|b|\n| c more | *z* words | %% note\n+ |\n"
    );
}

#[test]
fn expanding_one_row_preserves_other_blocks_leaf_edits() {
    let source = "|a|\n|d|\n|e|\n\nword\n\n|j|\n|k|\n";
    let target = "|a|\n||\n|e|\n\nchanged\n\n|z|\n|k|\n";
    assert_eq!(patch(source, target), target.replace("||", "| |"));
}

#[test]
fn derived_span_does_not_rewrite_the_row_above() {
    let source = "|a|b|\n|c|d|\n|e|f|\n";
    assert_eq!(
        patch(source, &source.replace('d', "^")),
        "|a|b|\n| c | ^ |\n|e|f|\n"
    );
}
