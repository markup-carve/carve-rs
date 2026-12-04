use carve::api::{self, ImportOptions};

fn import(html: &str) -> api::Imported {
    api::import_document(html, &ImportOptions::default()).expect("HTML import")
}

#[test]
fn trailing_empty_inline_nodes_leave_the_stanza_break() {
    for tail in [
        "<b></b>",
        "<em></em>",
        "<strong><i></i></strong>",
        "<code><br></code>",
        "<span></span><span></span><span></span>",
    ] {
        let html = format!(
            "<div class=\"line-block\" data-carve-line-block=\"\"><p>z<br>{tail}</p></div>"
        );
        assert_eq!(import(&html).source, "::: |\nz\\\n:::\n", "{tail}");
    }
}

#[test]
fn a_footnote_reference_after_the_break_is_content() {
    let html = "<div class=\"line-block\" data-carve-line-block=\"\"><p>z<br><sup class=\"footnote-ref\"><a href=\"#n\" role=\"doc-backlink\"></a></sup></p></div>";
    let got = import(html);
    assert!(got.source.contains("[^n]"), "{}", got.source);
}
