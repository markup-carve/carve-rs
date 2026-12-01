use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn raw_inline_contributes_only_text_to_image_alt() {
    let imported = Carve::new()
        .import_from(
            "![a `raw`{=a\u{85}b} c](img)\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(imported.source, "![a raw c](img)\n");
}
