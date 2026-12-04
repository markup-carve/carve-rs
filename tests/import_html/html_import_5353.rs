use carve::api::{self, ImportOptions};

#[test]
fn absent_comment_ids_pair_and_report_the_lost_range() {
    let html = "<p>x<span id=\"0\" class=\"comment-start\" data-author=\"A\">n</span>y<span id=\"0\" class=\"comment-end\"></span></p>";
    let got = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    assert_eq!(got.source, "x{#n#}{#0 author=A}y\n");
    assert_eq!(got.diagnostics.len(), 1);
    assert_eq!(got.diagnostics[0].code, "import-structure-repaired");
}

#[test]
fn contentful_end_without_an_id_keeps_its_child() {
    let html = "<p>x<span class=\"comment-start\">n</span>y<span class=\"comment-end\"><img src=\"a\" alt=\"a\"></span>z</p>";
    let got = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    assert!(got.source.contains("![a](a)"), "{}", got.source);
}
