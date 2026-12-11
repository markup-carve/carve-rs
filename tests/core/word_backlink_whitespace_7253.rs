//! carve#7253 (C2-M-106, C2-M-110): the space a removed note backlink leaves
//! at the start of its block is layout, not a whitespace normalization.

use carve::api::{self, ImportAdapter, ImportOptions};

fn word(html: &str) -> api::Imported {
    let options = {
        let mut value = ImportOptions::default();
        value.adapter = ("word").parse::<ImportAdapter>().ok().unwrap();
        value
    };
    api::import_document(html, &options).unwrap()
}

#[test]
fn reports_nothing_for_the_reproduction() {
    let result = word(
        "<div id=\"note\"><p><a name=\"target\" href=\"#ref\">1</a> The note.</p></div>\
         <p>Body<a href=\"#target\" name=\"ref\" class=\"footnote-ref\"><sup>1</sup></a> tail.</p>",
    );
    assert_eq!(result.source, "Body[^1] tail.\n\n[^1]: The note.\n");
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn drops_the_space_at_the_block_edge_only() {
    for (body, expected) in [
        ("<a href=\"#r\" id=\"n\">1</a> N", "N"),
        ("<sup><a href=\"#r\" id=\"n\">1</a></sup> N", "N"),
        (
            "Before <a href=\"#r\" id=\"n\">1</a> after",
            "Before  after",
        ),
    ] {
        let result = word(&format!(
            "<p>a<a href=\"#n\" id=\"r\">1</a></p><div><p>{body}</p></div>"
        ));
        assert_eq!(result.source, format!("a[^1]\n\n[^1]: {expected}\n"));
        assert!(
            result.diagnostics.is_empty(),
            "{body}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn keeps_the_space_behind_a_backlink_inside_a_span_after_prose() {
    let result = word(
        "<p>a<a href=\"#n\" id=\"r\">1</a></p><div><p>Before <span><a href=\"#r\" id=\"n\">1</a> after</span></p></div>",
    );
    assert_eq!(result.source, "a[^1]\n\n[^1]: Before [ after]{}\n");
}
