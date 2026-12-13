//! The note after a capped image remains available after earlier notes settle.
use carve::api::json::call;
use serde_json::{Value, json};

#[test]
fn note_after_capped_image_and_nested_caret_pairs() {
    let source = "[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*^[*^[*^[*^[*^[*^[*^[*^[*^[^[[^1]![ %%]]\n";
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .unwrap();
    assert_eq!(
        result["ok"]["html"].as_str().unwrap(),
        include_str!("capped_image_note_5917.expected.html")
    );
}

#[test]
fn extra_closer_keeps_the_existing_note() {
    let source = "[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*[*^[*^[*^[*^[*^[*^[*^[*^[*^[*^[*^[*^[[^1]![ %%]]]\n";
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .unwrap();
    assert_eq!(
        result["ok"]["html"].as_str().unwrap(),
        include_str!("capped_image_note_5917.extra_closer.html")
    );
}
