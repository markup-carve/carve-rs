//! carve#7316: an empty `<a>` with `href` is a spellable empty link
//! (C2-M-050, C2-M-069), not a dropped node.

use carve::api::{self, ImportOptions};

fn import(html: &str) -> (String, Vec<String>) {
    let got = api::import_document(html, &ImportOptions::default()).expect("import");
    let codes = got.diagnostics.iter().map(|d| d.code.to_string()).collect();
    (got.source, codes)
}

#[test]
fn keeps_an_empty_link_between_text() {
    assert_eq!(
        import("<p>a <a href=\"/u\"></a> b</p>"),
        ("a [](/u) b\n".to_string(), vec![])
    );
}

#[test]
fn keeps_an_empty_destination_link_as_a_heading_child() {
    assert_eq!(
        import("<h1><a href=\"\"></a></h1>"),
        ("= []()\n".to_string(), vec![])
    );
}

#[test]
fn keeps_an_attributed_link_without_a_lost_attribute() {
    assert_eq!(
        import("<p>a<a href=\"/u\" class=\"c\"></a>b</p>"),
        ("a[](/u){.c}b\n".to_string(), vec![])
    );
}

#[test]
fn keeps_a_link_whose_content_was_dropped() {
    assert_eq!(
        import("<p>a<a href=\"x\"><code></code></a>b</p>").0,
        "a[](x)b\n"
    );
}

#[test]
fn still_unwraps_an_anchor_without_href() {
    assert_eq!(import("<p>a <a></a> b</p>"), ("a  b\n".to_string(), vec![]));
}
