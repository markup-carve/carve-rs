//! GFM import regressions against carve-rs 0.1.14 found by the carve#7386
//! port sweep. Expected values are carve-js main and carve-php main.

use carve::api::json::call;
use serde_json::{Value, json};

fn import(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"]
        .as_str()
        .unwrap_or_else(|| panic!("{source:?}: {response}"))
        .to_string()
}

fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(import(source), *expected, "{source:?}");
    }
}


// carve-rs#5318: a note body that is a heading, a break, a fence or nothing opens
// no paragraph, so the next line can be a definition.
#[test]
fn definition_after_a_note_that_opens_no_paragraph() {
    check(&[
        ("[^x]: # H\n[a]: /u\n\nX\n", "X\n\n[^x]: = H\n\n[a]: /u\n"),
        ("[^x]: ***\n[a]: /u\n\nX\n", "X\n\n[^x]: ***\n\n[a]: /u\n"),
        ("> [^x]: # H\n> [a]: /u\n\nX[^x] [a]\n", ">\n\nX[^x] [a]\n\n[^x]: = H\n\n[a]: /u\n"),
        // A body paragraph takes the line lazily.
        ("[^x]: text\n[a]: /u\n\nX\n", "X\n\n[^x]: text\n  [a]: /u\n"),
    ]);
}

// carve-rs#5319: a line that continues a paragraph opens no note, however
// its label is spelled.
#[test]
fn indented_note_line_in_a_quoted_paragraph_is_text() {
    check(&[
        ("> Para\n>     [^a\\|b]: fake\n", "> Para\n> \\[^a|b]: fake\n"),
        ("> Para\n>     [^b]: fake\n", "> Para\n> \\[^b]: fake\n"),
        (">> Para\n>>     [^a\\|b]: fake\n", "> > Para\n> > \\[^a|b]: fake\n"),
        ("Para\n    [^a\\|b]: fake\n", "Para\n\\[^a|b]: fake\n"),
    ]);
}
