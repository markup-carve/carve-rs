//! Port of carve-js `import/test/djot-footnotes-heading-7549.test.ts` (carve#7549).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(input: &str, format: ImportFormat) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_from(
            input,
            format,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds");
    let messages = result.diagnostics.into_iter().map(|e| e.message).collect();
    (result.source, messages)
}

fn djot(input: &str) -> (String, Vec<String>) {
    import(input, ImportFormat::Djot)
}

#[test]
fn a_marked_heading_with_an_id_keeps_its_content() {
    for level in 1..=6 {
        for (attributes, name) in [
            (".footnotes", "class"),
            (".a .footnotes .b", "class"),
            ("role=doc-endnotes", "role"),
        ] {
            let hashes = "#".repeat(level);
            let equals = "=".repeat(level);
            let (source, messages) = djot(&format!(
                "{{#notes {attributes}}}\n{hashes} Notes\n\n1. x\n\npara\n"
            ));
            assert_eq!(
                source,
                format!("{{#notes}}\n{equals} Notes\n\n. x\n\npara\n")
            );
            assert_eq!(messages, [format!("Attribute {name} of a section dropped")]);
        }
    }
}

#[test]
fn a_heading_without_an_id_keeps_its_class() {
    let (source, messages) = djot("{.footnotes}\n## Notes\n\n1. x\n");
    assert_eq!(source, "{.footnotes}\n== Notes\n\n. x\n");
    assert!(messages.is_empty(), "{messages:?}");
}

#[test]
fn an_empty_heading_id_leaves_its_other_attributes_on_the_heading_5406() {
    for level in 1..=6 {
        let marks = "#".repeat(level);
        let heading = "=".repeat(level);
        let (source, messages) = djot(&format!("{{id=\"\" .lead}}\n{marks} R\n"));
        assert_eq!(source, format!("{{.lead}}\n{heading} R\n"));
        assert!(messages.is_empty(), "{messages:?}");
    }
    let (source, messages) = djot("{id=old id=\"\" .lead}\n# R\n");
    assert_eq!(source, "{.lead}\n= R\n");
    assert!(messages.is_empty(), "{messages:?}");
}

#[test]
fn marked_headings_inside_marked_sections_stay() {
    let input = "{#a .footnotes}\n# A\n\n1. x\n\n{#b role=doc-endnotes}\n## B\n\n***\n\n1. y\n";
    assert_eq!(
        djot(input).0,
        "{#a}\n= A\n\n. x\n\n{#b}\n== B\n\n***\n\n. y\n"
    );
}

#[test]
fn the_footnotes_of_the_same_document_are_still_read() {
    let input = "a[^1]\n\n{#notes .footnotes}\n# Notes\n\n1. x[^q]\n\n[^1]: one\n\n[^q]: two\n";
    assert_eq!(
        djot(input).0,
        "a[^1]\n\n{#notes}\n= Notes\n\n. x[^q]\n\n[^1]: one\n\n[^q]: two\n"
    );
}

#[test]
fn a_marked_html_section_with_a_heading_is_still_footnotes() {
    let html = "<p>a<a href=\"#fn1\" role=\"doc-noteref\">1</a></p>\
                <section class=\"footnotes\"><h2>Notes</h2><ol><li id=\"fn1\"><p>one</p></li></ol></section>";
    assert_eq!(import(html, ImportFormat::Html).0, "a[^1]\n\n[^1]: one\n");
}
