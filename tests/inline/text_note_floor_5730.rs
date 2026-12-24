//! carve-rs#5730: a `]` that closes no bracket leaves the text notes on the
//! stack, so they still bound the delimiters read inside them and keep the
//! count at the cap (C2-I-089, C2-I-118), as in carve-js.
use carve::api::json::call;
use serde_json::{Value, json};

fn html(source: &str) -> String {
    let r: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .unwrap();
    r["ok"]["html"].as_str().unwrap().to_string()
}

#[test]
fn trailing_note_opener_at_the_cap_stays_text() {
    let source = format!("*{}{}[[^1]]/[^]*^[*/[]", "^[*".repeat(39), "^[".repeat(165));
    let out = html(&source);
    assert!(
        out.contains("<sup>1</sup></a><em>[^]<strong>^[</strong></em>[]</p>"),
        "{out}"
    );
    assert!(!out.contains("fnref2"), "{out}");
}

#[test]
fn trailing_note_opener_behind_a_strong_span_closes() {
    let source = format!("{}^[*{}/[^]*[]^[*^[*[]", "[*".repeat(43), "/{".repeat(110));
    let out = html(&source);
    assert!(
        out.contains("/[^]<strong>[]^[</strong><a id=\"fnref1\""),
        "{out}"
    );
    // The last free entry is that of the note, so the star and the bracket in it are text.
    assert!(out.contains("<p>*[<a href=\"#fnref1\""), "{out}");
}
