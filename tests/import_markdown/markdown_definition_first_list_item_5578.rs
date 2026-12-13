use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn indented_paragraph_stays_in_definition_first_item() {
    let imported = Carve::new()
        .import_document(
            "- [r]: https://e\n\n\n  a\n",
            &ImportOptions::new(ImportFormat::Markdown),
        )
        .expect("import succeeds");
    assert_eq!(imported.source, "- a\n\n[r]: https://e\n");
}
