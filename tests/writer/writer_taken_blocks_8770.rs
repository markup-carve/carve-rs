//! carve#8770, C2-W-117, C2-W-124: each node that a fence in a math span takes in is reported once, at its own path.

use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

const FENCE: &str = "a\n\n```\n\nb";
const OUTER: &str = "structure-unspellable /0/0/0";

/// The losses of a document of `children`, each path without its `children` steps.
fn losses(children: &Value) -> Vec<String> {
    let tree = json!({ "type": "document", "astVersion": "3.0", "children": children });
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())
        .expect("a valid tree");
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("a write");
    let entries = written.diagnostics.iter();
    entries
        .map(|entry| {
            let path = entry.path.as_deref().unwrap_or("");
            format!("{} {}", entry.code, path.replace("/children", ""))
        })
        .collect()
}

fn paragraph(children: &Value) -> Value {
    json!({ "type": "paragraph", "children": children })
}

fn text(value: &str) -> Value {
    paragraph(&json!([{ "type": "text", "value": value }]))
}

fn math(value: &str) -> Value {
    paragraph(&json!([{ "type": "math", "display": false, "value": value }]))
}

fn quote(children: &Value) -> Value {
    json!({ "type": "block_quote", "children": children })
}

/// The losses of a quote with a math span and a quote of `children` in it.
fn nested(children: &Value) -> Vec<String> {
    losses(&json!([quote(&json!([math("a\n\nb"), quote(children)]))]))
}

#[test]
fn a_break_that_is_taken_in_is_reported() {
    assert_eq!(
        nested(&json!([math(FENCE), { "type": "thematic_break" }])),
        [
            OUTER,
            "structure-unspellable /0/1/0/0",
            "structure-unspellable /0/1/1"
        ]
    );
}

#[test]
fn an_equal_paragraph_before_the_fence_is_not_reported() {
    assert_eq!(
        nested(&json!([text("same"), math(FENCE), text("same")])),
        [
            OUTER,
            "structure-unspellable /0/1/1/0",
            "structure-unspellable /0/1/2"
        ]
    );
}

#[test]
fn a_paragraph_that_the_text_of_the_span_reads_back_as_is_reported() {
    assert_eq!(
        losses(&json!([math("a\n\nz\n\n```\n\nb"), text("z")])),
        ["structure-unspellable /0/0", "structure-unspellable /1"]
    );
}

#[test]
fn a_quote_that_is_taken_in_as_a_whole_is_reported_once() {
    let taken = quote(&json!([text("a"), quote(&json!([text("b")]))]));
    assert_eq!(
        losses(&json!([math(FENCE), taken])),
        ["structure-unspellable /0/0", "structure-unspellable /1"]
    );
}

#[test]
fn a_block_behind_the_end_of_the_fence_is_not_reported() {
    assert_eq!(
        losses(&json!([math(FENCE), text("a"), math(FENCE), text("a")])),
        [
            "structure-unspellable /0/0",
            "structure-unspellable /1",
            "structure-unspellable /2/0"
        ]
    );
}

#[test]
fn a_paragraph_of_two_texts_that_reads_back_is_not_reported() {
    let texts = json!([{ "type": "text", "value": "a" }, { "type": "text", "value": "b" }]);
    assert_eq!(
        nested(&json!([math("a\n\nb"), paragraph(&texts)])),
        [OUTER, "structure-unspellable /0/1/0/0"]
    );
}

#[test]
fn a_text_with_a_line_feed_is_reported_and_not_its_paragraph() {
    assert_eq!(
        nested(&json!([math("a\n\nb"), text("a\nb")])),
        [
            OUTER,
            "structure-unspellable /0/1/0/0",
            "field-unspellable /0/1/1/0/value"
        ]
    );
}

#[test]
fn each_code_span_is_reported_and_not_the_mark_around_it() {
    let strong = json!({ "type": "strong", "children": [{ "type": "math", "display": false, "value": "a\n\nb" }] });
    let marks = json!([strong, { "type": "text", "value": " x " }, strong]);
    assert_eq!(
        losses(&json!([paragraph(&marks)])),
        [OUTER, "structure-unspellable /0/2/0"]
    );
}

/// Such a title stands on one line, so its math span moves no block.
#[test]
fn a_block_beside_a_math_span_in_a_title_is_reported() {
    let title = json!([{ "type": "text", "value": "t " }, { "type": "math", "display": false, "value": "a\n\nb" }]);
    let div = json!({ "type": "div", "title": title, "children": [text("a")] });
    let found = losses(&json!([div, math(FENCE), text("b")]));
    for lost in ["structure-unspellable /1/0", "structure-unspellable /2"] {
        assert!(found.iter().any(|entry| entry == lost), "{found:?}");
    }
}

#[test]
fn a_line_of_a_line_block_that_is_taken_in_is_reported() {
    let line = |node: Value| json!({ "type": "line", "children": [node] });
    let lines = json!([
        line(json!({ "type": "math", "display": false, "value": "a\n\nb" })),
        line(json!({ "type": "text", "value": "second" }))
    ]);
    let block = json!({ "type": "line_block", "children": lines });
    assert_eq!(
        losses(&json!([math(FENCE), block])),
        [
            "structure-unspellable /0/0",
            "structure-unspellable /1/0/0",
            "structure-unspellable /1/1"
        ]
    );
}

#[test]
fn fields_and_line_feeds_that_a_lost_block_loses_by_itself_are_reported() {
    let lost = ["structure-unspellable /0/0", "structure-unspellable /1"];
    let heading =
        json!({ "type": "heading", "level": 7, "children": [{ "type": "text", "value": "h" }] });
    let found = losses(&json!([math(FENCE), heading]));
    assert_eq!(found, [lost[0], lost[1], "field-unspellable /1/level"]);
    let mut captioned = quote(&json!([text("q")]));
    captioned["caption"] = json!({ "type": "caption", "children": [text("x\ny")] });
    let found = losses(&json!([math(FENCE), captioned]));
    let value = "field-unspellable /1/caption/0/0/value";
    assert_eq!(found, [lost[0], lost[1], value]);
}

#[test]
fn blocks_beside_one_that_gives_no_block_or_two_are_found() {
    let breaks = paragraph(&json!([{ "type": "soft_break" }, { "type": "soft_break" }]));
    let found = losses(&json!([text(""), text("same"), math("a\n\nb"), breaks]));
    assert!(!found.contains(&"structure-unspellable /1".to_string()));
    let behind = quote(&json!([math(FENCE), text("hi")]));
    let found = losses(&json!([breaks, behind]));
    assert!(found.contains(&"structure-unspellable /1/1".to_string()));
}

/// The code repair writes `x`, line feed, `y` on one line.
#[test]
fn a_repaired_code_span_elsewhere_hides_no_loss() {
    let inner = quote(&json!([math(FENCE), text("same")]));
    let found = losses(&json!([
        quote(&json!([math("a\n\nb"), inner])),
        paragraph(&json!([{ "type": "code", "value": "x \ny" }]))
    ]));
    assert!(found.contains(&"structure-unspellable /0/1/1".to_string()));
}

#[test]
fn blocks_of_a_list_that_an_empty_paragraph_splits_are_found() {
    let item = |children: Value| json!({ "type": "list_item", "children": children });
    let items = json!([
        item(json!([text("one"), text("")])),
        item(json!([text("two")]))
    ]);
    let marker = json!({ "kind": "bullet", "char": "-" });
    let list = json!({ "type": "list", "marker": marker, "spacing": "loose", "children": items });
    let block = quote(&json!([list]));
    let found = losses(&json!([block, math(FENCE), block]));
    assert!(
        found.contains(&"structure-unspellable /2/0/0/0".to_string()),
        "{found:?}"
    );
}
