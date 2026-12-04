//! carve#6666, C2-W-044: a bare-dot item whose text starts `. ` uses decimal markers.
use carve::api::json::call;
use serde_json::{Value, json};

fn reply(request: &Value) -> Value {
    serde_json::from_str(&call(&request.to_string())).unwrap()
}

fn formatted(source: &str) -> String {
    let response = reply(&json!({"call": "format", "source": source}));
    response["ok"]["source"].as_str().unwrap().to_string()
}

#[test]
fn bare_dot_text_uses_digits_in_each_container() {
    for (input, expected) in [
        (". \\. . x\n", "1. . . x\n"),
        ("- . \\. . x\n", "- 1. . . x\n"),
        ("> . \\. . x\n", "> 1. . . x\n"),
        (". a\n. \\. . x\n", "1. a\n2. . . x\n"),
        (". [ ] \\. x\n", ". [ ] \\. x\n"),
        (".{#x} \\. x\n", "1.{#x} \\. x\n"),
    ] {
        assert_eq!(formatted(input), expected, "{input:?}");
    }
}

#[test]
fn html_import_bare_dot_text_uses_digits() {
    let response = reply(
        &json!({"call": "importDocument", "from": "html", "source": "<ol><li>. . x</li></ol>"}),
    );
    assert_eq!(
        response["ok"]["source"].as_str(),
        Some("1. . . x\n"),
        "{response}"
    );
}
