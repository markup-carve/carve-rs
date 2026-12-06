use carve::api::{self, ImportOptions};

#[test]
fn contentful_end_without_an_id_keeps_its_child() {
    let html = "<p>x<span class=\"comment-start\">n</span>y<span class=\"comment-end\"><img src=\"a\" alt=\"a\"></span>z</p>";
    let got = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    assert!(got.source.contains("![a](a)"), "{}", got.source);
}
