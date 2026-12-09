//! carve-rs#5704: a `^[` that stays open even with its caret pairs ordinary is
//! text, and no later `]` closes it, so a note behind it forms (C2-I-089).
use carve::api::json::call;
use serde_json::{Value, json};

fn html(source: &str) -> String {
    let r: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .unwrap();
    r["ok"]["html"].as_str().unwrap().to_string()
}

const REF: &str = "<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>";

fn note(body: &str) -> String {
    format!(
        "<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>{body}<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    )
}

#[test]
fn note_behind_an_unclosed_opener_forms() {
    assert_eq!(
        html("^[^[^[][[]][^[]]"),
        format!("<p>^[{REF}[^[]]</p>\n{}", note("^[][[]"))
    );
    assert_eq!(
        html("^[[^[] [/^[^[][[]]]]"),
        format!("<p>^[[^[] [/{REF}]]</p>\n{}", note("^[][[]"))
    );
}

#[test]
fn unclosed_text_notes_keep_their_depth() {
    let units = |n: usize| html(&format!("{}x*", "^[*".repeat(n)));
    assert_eq!(units(101).matches("<strong>").count(), 50);
    assert_eq!(units(103).matches("<strong>").count(), 51);
}
