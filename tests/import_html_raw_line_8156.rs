use carve::api::{ImportFormat, ImportOptions, import_document};

#[test]
fn dropped_raw_span_keeps_line_end_detection() {
    let options = ImportOptions::new(ImportFormat::Html);
    let simple = import_document("<p>x<br></p>", &options).unwrap().source;
    let raw = import_document(
        "<p>x<br><span data-carve-raw=\"html\">raw</span></p>",
        &options,
    )
    .unwrap()
    .source;
    assert_eq!(raw, simple);
}
