use carve::api::{self, ImportOptions};

#[test]
fn contentful_end_without_an_id_is_dropped_with_its_child() {
    let html = "<p>x<span class=\"comment-start\">n</span>y<span class=\"comment-end\"><img src=\"a\" alt=\"a\"></span>z</p>";
    let got = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    // C2-M-113: the end span is dropped; the range between is lost.
    assert_eq!(got.source, "x{#n#}yz\n");
}
