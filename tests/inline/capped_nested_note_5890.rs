use carve::api::json::call;
use serde_json::{Value, json};

#[test]
fn adjacent_capped_note_depth_leaves_caret_pairs_as_text() {
    let source = format!("{}{}^[^[[^1]![ %%]]", "[*".repeat(98), "^[*".repeat(2));
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .expect("render response is JSON");
    let html = response["ok"]["html"]
        .as_str()
        .expect("render returns HTML");
    assert!(!html.contains("role=\"doc-noteref\""), "{html}");
    assert!(!html.contains("role=\"doc-endnotes\""), "{html}");
}
