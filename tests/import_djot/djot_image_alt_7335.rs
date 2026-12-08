use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn image_alt_keeps_note_label_with_escaped_bracket() {
    let result = Carve::new()
        .import_document(
            "![T[^a\\[b]c]](/i)",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .unwrap();
    assert_eq!(result.source, "![Ta\\\\[bc]](/i)\n");
}

#[test]
fn image_alt_keeps_note_label_with_escaped_closing_bracket() {
    let result = Carve::new()
        .import_document("![T[^a\\]b]c](/i)", &ImportOptions::new(ImportFormat::Djot))
        .unwrap();
    assert_eq!(result.source, format!("{}\n", r"![Ta\b\]c](/i)"));
}
