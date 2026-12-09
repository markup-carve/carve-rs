//! carve#7956: only a note the first pass left open is retried with its
//! caret pairs ordinary (C2-I-089). Past the cap (C2-I-118) a `^[` the first
//! pass read as text opens in a later pass once the note before it closed;
//! left open there, it stays text.
use carve::api::json::call;
use serde_json::{Value, json};

fn html(source: &str) -> String {
    let r: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .unwrap();
    r["ok"]["html"].as_str().unwrap().to_string()
}

fn ref_link(n: usize) -> String {
    format!("<a id=\"fnref{n}\" href=\"#fn{n}\" role=\"doc-noteref\"><sup>{n}</sup></a>")
}

fn note(body: &str) -> String {
    format!(
        "<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>{body}<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    )
}

#[test]
fn second_note_behind_a_note_at_the_cap_stays_text() {
    let run = "[".repeat(198);
    assert_eq!(
        html(&format!("{run}*^[[^1]^[[^1]")),
        format!("<p>{run}*{}^[[^1]</p>\n{}", ref_link(1), note("[^1"))
    );
}

#[test]
fn ticket_inputs_form_one_note() {
    let run = "[".repeat(201);
    assert_eq!(
        html(&format!(
            "{run}]*[^][^1]^[/*}}/^[*^[^[^[***[^[^[*[^]^[*}}[[^1]*["
        )),
        format!(
            "<p>{run}]<strong>[^][^1]{}^[</strong>}}[[^1]*[</p>\n{}",
            ref_link(1),
            note("/*}/^[*^[^[^[***[^[^[*[^")
        )
    );
    let run = "[".repeat(200);
    assert_eq!(
        html(&format!(
            "{run}*[*}}[*}}*]x ^[***x[* /*}}[^1]***^[^[*[^[*****}}*[^]/***^[^[^[*^[^["
        )),
        format!(
            "<p>{run}*[*}}[*}}*]x {}***^[^[*[^[*****}}*[^]/***^[^[^[*^[^[</p>\n{}",
            ref_link(1),
            note("***x[* /*}[^1")
        )
    );
}

#[test]
fn note_a_later_pass_opens_after_an_image_pass_is_retried() {
    // The first pass narrows only images (C2-I-074); the note pass after it
    // still retries the note it leaves open.
    let run = "[".repeat(198);
    let out = html(&format!("{run}^[a ![a %% ] ]\n[[^1] ] ]"));
    assert_eq!(out.matches("role=\"doc-noteref\"").count(), 1, "{out}");
}
