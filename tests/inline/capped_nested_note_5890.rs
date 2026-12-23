use carve::api::json::call;
use serde_json::{Value, json};

#[test]
fn adjacent_capped_note_reads_as_without_the_comment() {
    let source = format!("{}{}^[^[[^1]![ %%]]", "[*".repeat(98), "^[*".repeat(2));
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .expect("render response is JSON");
    let html = response["ok"]["html"]
        .as_str()
        .expect("render returns HTML");
    // C2-I-024: the `![` forms no image, so the `%%` behind it is a comment.
    let bare = source
        .strip_suffix(" %%]]")
        .expect("the source ends with the comment");
    assert_eq!(html, carve::render(bare, &carve::RenderOptions::default()));
    assert_eq!(html.matches("role=\"doc-noteref\"").count(), 1, "{html}");
}
