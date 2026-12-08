use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn raw_inline_contributes_only_text_to_image_alt() {
    let imported = Carve::new()
        .import_document(
            "![a `raw`{=a\u{85}b} c](img)\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .unwrap();
    assert_eq!(imported.source, "![a raw c](img)\n");
}
