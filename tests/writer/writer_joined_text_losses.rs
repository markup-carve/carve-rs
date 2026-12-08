//! C2-W-117: a joined write reports each supplied text value that cannot read back.

use carve::api::{self, Carve, WriteOptions};
use serde_json::json;

fn losses(values: &[&str]) -> Vec<String> {
    let children: Vec<_> = values
        .iter()
        .map(|value| json!({"type":"text", "value":value}))
        .collect();
    let input = json!({"astVersion":"3.0", "type":"document", "children":[{"type":"paragraph", "children":children}]});
    let tree =
        api::decode_tree(&input.to_string(), &api::TreeReadOptions::default()).expect("tree");
    Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write")
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect()
}

#[test]
fn loss_in_second_joined_text_names_second_value() {
    assert_eq!(
        losses(&["a", "@line\nb"]),
        ["field-unspellable /children/0/children/1/value"]
    );
}

#[test]
fn line_break_in_each_joined_text_names_both_values() {
    assert_eq!(
        losses(&["@line\nb", "@line\nb"]),
        [
            "field-unspellable /children/0/children/0/value",
            "field-unspellable /children/0/children/1/value",
        ]
    );
}

#[test]
fn later_piece_precedes_a_loss_in_the_next_block() {
    let input = json!({"astVersion":"3.0", "type":"document", "children":[
        {"type":"paragraph", "children":[{"type":"text", "value":"@line\nb"}, {"type":"text", "value":"@line\nb"}]},
        {"type":"paragraph", "children":[{"type":"text", "value":"@line\nb"}]}
    ]});
    let tree =
        api::decode_tree(&input.to_string(), &api::TreeReadOptions::default()).expect("tree");
    let paths: Vec<_> = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write")
        .diagnostics
        .iter()
        .map(|entry| entry.path.as_deref().unwrap_or("").to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "/children/0/children/0/value",
            "/children/0/children/1/value",
            "/children/1/children/0/value",
        ]
    );
}

#[test]
fn carriage_return_in_a_later_value_is_not_a_loss() {
    assert_eq!(
        losses(&["@line\nb", "a\rb"]),
        ["field-unspellable /children/0/children/0/value"]
    );
}
