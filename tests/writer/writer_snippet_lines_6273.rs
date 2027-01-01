//! C2-W-159, C2-W-124: each line break of a snippet value is a space, reported once at its own path. The definition is
//! reported only where its value writes nothing.

use carve::api::{Carve, Entry, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn document(children: &Value) -> Value {
    json!({"type": "document", "astVersion": "3.0", "children": [
        {"type": "snippet_definition", "name": "v", "children": children},
        {"type": "paragraph", "children": [{"type": "text", "value": "p"}]}
    ]})
}

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

fn paths(entries: &[Entry]) -> Vec<&str> {
    entries
        .iter()
        .map(|entry| entry.path.as_deref().unwrap_or(""))
        .collect()
}

/// Checks the written line and the paths of its losses below `/children/`.
fn check(children: &Value, line: &str, lost: &[&str]) {
    let tree = decode_tree(&document(children).to_string(), &TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let lost: Vec<String> = lost.iter().map(|at| format!("/children/{at}")).collect();
    assert_eq!(written.source, format!("{line}\n\np\n"), "{children}");
    assert_eq!(paths(&written.diagnostics), lost, "{children}");
}

#[test]
fn a_break_of_the_value_is_reported_at_its_path() {
    let (soft, hard) = (json!({"type": "soft_break"}), json!({"type": "hard_break"}));
    check(
        &json!([text("a"), soft, text("b")]),
        "{$v}: a b",
        &["0/children/1"],
    );
    check(
        &json!([text("a"), hard, text("b"), soft, text("c")]),
        "{$v}: a b c",
        &["0/children/1", "0/children/3"],
    );
    check(
        &json!([text("a "), soft, text("b")]),
        "{$v}: a b",
        &["0/children/1"],
    );
    let space = json!({"type": "non_breaking_space"});
    check(
        &json!([text("a"), space, soft, text("b")]),
        "{$v}: a\\  b",
        &["0/children/2"],
    );
}

#[test]
fn only_a_hard_break_that_ends_the_value_is_kept() {
    let (soft, hard) = (json!({"type": "soft_break"}), json!({"type": "hard_break"}));
    check(&json!([text("a"), soft]), "{$v}: a", &["0/children/1"]);
    check(&json!([text("a"), hard]), "{$v}: a\\", &[]);
    check(
        &json!([text("a"), hard, text("")]),
        "{$v}: a\\",
        &["0/children/2"],
    );
    let comment = json!({"type": "comment", "form": "line", "value": "x"});
    check(
        &json!([text("a"), comment, hard]),
        "{$v}: a %% x",
        &["0/children/2"],
    );
    check(
        &json!([{"type": "small_caps", "children": [text("a"), hard]}]),
        "{$v}: a",
        &["0/children/0", "0/children/0/children/1"],
    );
}

#[test]
fn a_break_below_the_value_is_reported_at_its_path() {
    let (soft, hard) = (json!({"type": "soft_break"}), json!({"type": "hard_break"}));
    check(
        &json!([{"type": "strong", "children": [text("a"), soft, text("b")]}]),
        "{$v}: *a b*",
        &["0/children/0/children/1"],
    );
    check(
        &json!([{"type": "ruby", "pairs": [
            {"type": "ruby_pair", "base": [text("a"), hard, text("b")], "annotation": [text("r")]}
        ]}]),
        "{$v}: a b(r)",
        &["0/children/0", "0/children/0/pairs/0/base/1"],
    );
}

#[test]
fn a_definition_without_a_value_is_reported_too() {
    let soft = json!({"type": "soft_break"});
    check(&json!([soft]), "{$v}:", &["0", "0/children/0"]);
    check(
        &json!([soft, {"type": "small_caps", "children": [soft]}]),
        "{$v}:",
        &[
            "0",
            "0/children/0",
            "0/children/1",
            "0/children/1/children/0",
        ],
    );
}

#[test]
fn a_line_feed_of_a_text_is_reported_at_that_text() {
    check(&json!([text("a\nb")]), "{$v}: a b", &["0/children/0/value"]);
    check(
        &json!([text("a"), text("b\nc")]),
        "{$v}: ab c",
        &["0/children/1/value"],
    );
}

#[test]
fn a_break_in_a_slot_that_is_not_written_is_no_loss_of_its_own() {
    let soft = json!({"type": "soft_break"});
    let description = json!([{"type": "paragraph", "children": [text("x"), soft, text("y")]}]);
    let image = json!({"type": "image", "src": "u", "alt": "a", "longDescription": description});
    check(
        &json!([image, soft, text("b")]),
        "{$v}: ![a](u) b",
        &["0/children/0/longDescription", "0/children/1"],
    );
}

#[test]
fn a_pair_without_content_leaves_the_definition_without_a_value() {
    let soft = json!({"type": "soft_break"});
    check(
        &json!([soft, {"type": "strong", "children": [text("")]}]),
        "{$v}:",
        &["0", "0/children/0", "0/children/1"],
    );
}

#[test]
fn the_report_keeps_the_position_of_the_break() {
    let pos = json!({"startLine": 1, "startColumn": 7, "startOffset": 6,
        "endLine": 1, "endColumn": 8, "endOffset": 7});
    let tree = document(&json!([text("a"), {"type": "soft_break", "pos": pos}, text("b")]));
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let range = written.diagnostics[0].range.unwrap();
    assert_eq!((range.start_offset, range.end_offset), (6, 7));
}

#[test]
fn a_break_in_a_fallback_is_a_loss_only_where_the_source_is_lost() {
    let mut tree = document(&json!([]));
    tree["extensions"] = json!([{"name": "x.box", "version": "1", "required": false, "slots": []}]);
    let extension = json!({"type": "inline_extension", "name": "x.box", "version": "1", "children": [],
        "fallback": [text("a"), {"type": "soft_break"}, text("b")],
        "source": {"form": "inline", "name": "box", "body": "foo"}});
    let at = "/children/0/children/1";
    // C2-X-049: no source form starts behind a letter.
    for (before, line, lost) in [
        ("q ", "{$v}: q :box[foo]", vec![]),
        (
            "q",
            "{$v}: qa b",
            vec![
                "/extensions".to_string(),
                at.to_string(),
                format!("{at}/fallback/1"),
            ],
        ),
    ] {
        tree["children"][0]["children"] = json!([text(before), extension]);
        let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
        let written = Carve::new()
            .write_with_diagnostics(&tree, &WriteOptions::default())
            .unwrap();
        assert_eq!(written.source, format!("{line}\n\np\n"));
        assert_eq!(paths(&written.diagnostics), lost);
    }
}
