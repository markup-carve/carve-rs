//! GFM note labels match as written: a character reference keeps a label apart
//! (carve-rs#5178), and an escaped pipe in a table cell keeps the reference
//! text unless a definition has the label (carve-rs#5181, carve#7386).

use carve::api::{self, RenderOptions, json::call};
use serde_json::{Value, json};

fn import(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"].as_str().unwrap().to_string()
}

#[test]
fn character_reference_keeps_note_labels_apart() {
    let source = "X[^a&#49;] Y[^a1]\n\n[^a&#49;]: One.\n\n[^a1]: Two.\n";
    let carve = import(source);
    assert_eq!(carve, source);
    let html = api::render(&carve, &RenderOptions::default()).unwrap();
    assert_eq!(
        html,
        concat!(
            "<p>X<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>",
            " Y<a id=\"fnref2\" href=\"#fn2\" role=\"doc-noteref\"><sup>2</sup></a></p>\n",
            "<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n",
            "    <li id=\"fn1\">\n      <p>One.<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n",
            "    <li id=\"fn2\">\n      <p>Two.<a href=\"#fnref2\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n",
            "  </ol>\n</section>",
        )
    );
}

#[test]
fn character_reference_labels_in_family() {
    for (source, expected) in [
        (
            "Y[^a1] X[^a&#49;]\n\n[^a1]: Two.\n\n[^a&#49;]: One.\n",
            "Y[^a1] X[^a&#49;]\n\n[^a1]: Two.\n\n[^a&#49;]: One.\n",
        ),
        (
            "X[^a&#x31;] Y[^a1]\n\n[^a&#x31;]: One.\n\n[^a1]: Two.\n",
            "X[^a&#x31;] Y[^a1]\n\n[^a&#x31;]: One.\n\n[^a1]: Two.\n",
        ),
        (
            "X[^a&amp;] Y[^a&]\n\n[^a&amp;]: One.\n\n[^a&]: Two.\n",
            "X[^a&amp;] Y[^a&]\n\n[^a&amp;]: One.\n\n[^a&]: Two.\n",
        ),
        (
            "> X[^a&#49;] Y[^a1]\n>\n> [^a&#49;]: One.\n\n[^a1]: Two.\n",
            "> X[^a&#49;] Y[^a1]\n\n[^a&#49;]: One.\n\n[^a1]: Two.\n",
        ),
    ] {
        assert_eq!(import(source), expected, "{source:?}");
    }
}

// carve#7386 ruling: a note definition that interrupts a paragraph matches the cell call.
#[test]
fn escaped_pipe_cell_reference_meets_an_interrupting_definition() {
    assert_eq!(
        import("Para[^a|b]\n[^a|b]: Note.\n\n| T[^a\\|b] |\n|---|\n"),
        "Para[^a%7Cb]\n\n|= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n"
    );
}

#[test]
fn a_definition_line_in_code_is_not_a_definition() {
    assert_eq!(
        import("Para[^a|b]\n[^a|b]: Note.\n\n# H\n\n    [^a|b]: fake\n\n| T[^a\\|b] |\n|---|\n"),
        "Para[^a%7Cb]\n\n= H\n\n```\n[^a|b]: fake\n```\n\n|= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n"
    );
}

#[test]
fn escaped_pipe_cell_reference_with_a_definition_stays_live() {
    assert_eq!(
        import("[^a|b]: Note.\n\n| T[^a\\|b] |\n|---|\n"),
        "|= T[^a%7Cb] |\n\n[^a%7Cb]: Note.\n"
    );
}
