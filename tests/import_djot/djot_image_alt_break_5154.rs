use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn nested_image_alt_flattens_hard_breaks_to_line_feeds() {
    let imported = Carve::new()
        .import_document(
            "![a\\\n![a\\\nx](u)](u)\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .unwrap();
    assert_eq!(imported.source, "![a\na\nx](u)\n");
}
