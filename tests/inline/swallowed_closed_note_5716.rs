//! carve-rs#5716: a note that closed with no caret pair inside, swallowed by
//! a demoting note, is read on its own from where that note opened (C2-I-089
//! with C2-I-118). There the cap leaves room for a `[` the swallowed reading
//! kept as text, so the note stays open and is text.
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

fn run(n: usize) -> String {
    "^[".repeat(n)
}

#[test]
fn note_at_the_cap_around_a_capped_bracket_is_text() {
    for tail in ["[]", "[x]"] {
        let source = format!("{}{tail}", run(200));
        assert_eq!(html(&source), format!("<p>{source}</p>"), "{tail}");
    }
}

#[test]
fn neighbors_of_the_cap_keep_their_reading() {
    let source = format!("{}[]", run(199));
    assert_eq!(html(&source), format!("<p>{source}</p>"));
    assert_eq!(
        html(&format!("{}]", run(200))),
        format!("<p>{}{REF}</p>\n{}", run(199), note(""))
    );
    assert_eq!(
        html(&format!("{}]^[[a]", run(200))),
        format!("<p>{}{REF}^[[a]</p>\n{}", run(199), note(""))
    );
}

#[test]
fn later_note_behind_the_text_run_forms() {
    assert_eq!(
        html(&format!("{}]^^[x]^[[x]`", run(201))),
        format!("<p>{}]^{REF}^[[x]`</p>\n{}", run(201), note("x"))
    );
}
