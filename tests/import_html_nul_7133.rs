//! carve#7133: U+0000 in HTML text imports as U+FFFD (C2-M-003, C2-A-044),
//! ported from carve-js#5880.

use carve::api::{ImportOptions, import_document};

fn import(html: &str) -> carve::api::Imported {
    import_document(html, &ImportOptions::default()).expect("HTML import")
}

#[test]
fn nul_in_text_and_attribute_is_replacement_character() {
    let got = import("<h1>a\0b</h1><p title=\"x\0y\">c<code>d\0e</code></p>");
    assert_eq!(
        got.source,
        "= a\u{fffd}b\n\n{title=x\u{fffd}y}\nc`d\u{fffd}e`\n"
    );
}

#[test]
fn nul_keeps_report_offsets_on_the_input() {
    let got = import("<p>a\0b <a href=\"javascript:x\">t</a></p>");
    assert_eq!(got.source, "a\u{fffd}b t\n");
    let ranges: Vec<_> = got
        .diagnostics
        .iter()
        .map(|d| {
            (
                d.code.as_str(),
                d.range.as_ref().map(|r| (r.start_offset, r.end_offset)),
            )
        })
        .collect();
    assert_eq!(ranges, [("import-destination-denied", Some((7, 35)))]);
}
