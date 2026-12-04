//! carve-js#5815: a GFM image description is its plain string, so raw HTML in
//! it is no alt text (GFM images). Ports carve-js 0.1.17
//! `test/a-dropped-destination-is-modeled-as-what-the-import-writes.test.ts`
//! as carve-js 0.2 settled it.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_denied_image_keeps_the_plain_alt_text() {
    assert_eq!(imported("x ![<b>a</b>](data:x) y\n"), "x a y\n");
    assert_eq!(imported("x ![<x-y>a](data:x) y\n"), "x a y\n");
}

#[test]
fn an_image_alt_drops_raw_html_and_keeps_code() {
    assert_eq!(imported("x ![<b>a</b>](/ok) y\n"), "x ![a](/ok) y\n");
    assert_eq!(
        imported("x ![a <!-- c --> b](/ok) y\n"),
        "x ![a  b](/ok) y\n"
    );
    assert_eq!(imported("x ![`<b>`](/ok) y\n"), "x ![<b>](/ok) y\n");
    assert_eq!(imported("<b>z</b> ![<i>a</i>](/ok)\n"), "*z* ![a](/ok)\n");
}
