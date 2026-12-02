use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn image_alt_keeps_note_label_with_escaped_bracket() {
    let result = Carve::new()
        .import_from(
            "![T[^a\\[b]c]](/i)",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "![Ta\\\\[bc]](/i)\n");
}

#[test]
fn image_alt_keeps_note_label_with_escaped_closing_bracket() {
    let result = Carve::new()
        .import_from(
            "![T[^a\\]b]c](/i)",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, format!("{}\n", r"![Ta\\\]bc](/i)"));
}
