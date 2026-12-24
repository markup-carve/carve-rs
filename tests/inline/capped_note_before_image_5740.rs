use carve::api::json::call;
use serde_json::{Value, json};

#[test]
fn note_forms_before_an_image_with_a_line_comment_at_the_cap() {
    let source = format!("{}^[*^[*^[^[[^1]![ %%]]", "[*".repeat(97));
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .expect("render response is JSON");
    let html = response["ok"]["html"]
        .as_str()
        .expect("render returns HTML");
    assert_eq!(html.matches("role=\"doc-noteref\"").count(), 1, "{html}");
    assert!(html.contains("role=\"doc-endnotes\""), "{html}");
    assert!(html.contains("<p>[^1<a href=\"#fnref1\""), "{html}");
}

#[test]
fn longer_nested_note_run_still_settles_within_the_pass_cap() {
    let source = format!("{}{}^[[^1]![ %%]]]", "[*".repeat(93), "^[*".repeat(7));
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .expect("render response is JSON");
    let html = response["ok"]["html"]
        .as_str()
        .expect("render returns HTML");
    assert_eq!(html.matches("role=\"doc-noteref\"").count(), 1, "{html}");
}

#[test]
fn fewer_open_notes_read_as_without_the_comment() {
    let source = format!("{}{}^[[^1]![ %%]]", "[*".repeat(98), "^[*".repeat(3));
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .expect("render response is JSON");
    let html = response["ok"]["html"]
        .as_str()
        .expect("render returns HTML");
    assert_eq!(html.matches("role=\"doc-noteref\"").count(), 1, "{html}");
}

#[test]
fn a_note_without_room_for_a_bracket_forms_in_front_of_a_comment() {
    let source = format!("{}^[[^1]^[^[*^[*^[[^1]^[[[^1]![ %%]]", "[*".repeat(98));
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .expect("render response is JSON");
    let html = response["ok"]["html"]
        .as_str()
        .expect("render returns HTML");
    assert_eq!(html.matches("role=\"doc-noteref\"").count(), 1, "{html}");
    assert!(html.contains("<p>[^1<a href=\"#fnref1\""), "{html}");
}
