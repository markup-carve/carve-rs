//! A note that takes the last free entry has no room for a bracket in it, so the next `]` closes it
//! (C2-I-089, C2-I-118, CC-8872). The unclosed notes in front keep their entries.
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
fn note_at_the_cap_closes_at_the_closer_of_a_capped_bracket() {
    for (tail, body) in [("[]", "["), ("[x]", "[x")] {
        let html = html(&format!("{}{tail}", run(200)));
        let expected = format!("<p>{}{REF}</p>\n{}", run(199), note(body));
        assert_eq!(html, expected, "{tail}");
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
    let html = html(&format!("{}]^[[a]", run(200)));
    assert!(
        html.starts_with(&format!("<p>{}{REF}<a id=\"fnref2\"", run(199))),
        "{html}"
    );
    assert!(html.contains("<p>[a<a href=\"#fnref2\""), "{html}");
}

#[test]
fn later_notes_behind_the_text_run_form() {
    let html = html(&format!("{}]^^[x]^[[x]`", run(201)));
    assert!(
        html.starts_with(&format!("<p>{}{REF}^<a id=\"fnref2\"", run(199))),
        "{html}"
    );
    for (body, number) in [("^[", 1), ("x", 2), ("[x", 3)] {
        assert!(
            html.contains(&format!("<p>{body}<a href=\"#fnref{number}\"")),
            "{html}"
        );
    }
}
