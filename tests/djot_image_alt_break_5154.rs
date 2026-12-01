use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn nested_image_alt_flattens_hard_breaks_to_line_feeds() {
    let imported = Carve::new()
        .import_from(
            "![a\\\n![a\\\nx](u)](u)\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(imported.source, "![a\na\nx](u)\n");
}
