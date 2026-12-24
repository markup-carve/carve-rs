//! carve-rs#5720, #5721: once a caret pair was read in a note, every note the
//! first pass left open is retried and, left open again, is text that keeps
//! its depth entry, past the cap too (C2-I-089, C2-I-118, carve#7922).
use carve::api::json::call;
use serde_json::{Value, json};

fn html(source: &str) -> String {
    let r: Value = serde_json::from_str(&call(
        &json!({"call": "render", "source": source}).to_string(),
    ))
    .unwrap();
    r["ok"]["html"].as_str().unwrap().to_string()
}

const UNIT: &str = "^[^[*[^]";
const STRONG: &str = "<strong>[^]^[^[</strong>[^]^[^[";

/// The paragraph of `source` with `#` for each note, and the content of the notes.
fn notes(source: &str) -> (String, Vec<String>) {
    let html = html(source);
    let (paragraph, section) = html.split_once("\n<section").expect("a note");
    let mut paragraph = paragraph.to_string();
    let mut bodies = Vec::new();
    for item in section.split("<p>").skip(1) {
        let n = bodies.len() + 1;
        let link =
            format!("<a id=\"fnref{n}\" href=\"#fn{n}\" role=\"doc-noteref\"><sup>{n}</sup></a>");
        paragraph = paragraph.replacen(&link, "#", 1);
        bodies.push(item.split("<a href").next().unwrap_or_default().to_string());
    }
    (paragraph, bodies)
}

#[test]
fn ticket_units_pair_fifty_strong_spans() {
    let units = UNIT.repeat(101);
    assert_eq!(
        notes(&format!("{units}^[*^[*")),
        (
            format!(
                "<p>^[^[{}<strong>[^]^[##^[</strong>^[*</p>",
                STRONG.repeat(49)
            ),
            vec!["*[^".to_string(), "^[*[^".to_string()],
        )
    );
}

#[test]
fn units_past_the_cap_without_a_tail() {
    assert_eq!(
        notes(&UNIT.repeat(102)),
        (
            format!("<p>^[^[{}*[^]^[###</p>", STRONG.repeat(49)),
            vec!["*[^".to_string(), "^[*[^".to_string(), "^[*[^".to_string()],
        )
    );
}

#[test]
fn settled_note_at_the_cap_leaves_no_room_for_a_bracket() {
    let run = "^[".repeat(198);
    assert_eq!(
        notes(&format!("{run}*[^]^[^[*[^]^[*[a*")),
        (
            format!("<p>{run}<strong>[^]^[#^[</strong>[a*</p>"),
            vec!["*[^".to_string()],
        )
    );
}

#[test]
fn caret_behind_a_formed_note_past_the_cap_stays_text() {
    let run = "^[".repeat(200);
    let out = html(&format!("{run}[^a]*]^[^[[^a]"));
    assert!(out.contains("<sup>1</sup></a>^[^[[^a]</p>"), "{out}");
    assert!(!out.contains("fnref2"), "{out}");
}
