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

#[test]
fn later_indented_blocks_stay_in_definition_first_item() {
    for (input, expected) in [
        (
            "- [r]: https://e\n\n\n  a\n\n  b\n",
            "- a\n\n  b\n\n[r]: https://e\n",
        ),
        (
            "- [r]: https://e\n\n\n  a\n\n  - b\n",
            "- a\n  - b\n\n[r]: https://e\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Markdown))
            .expect("import succeeds");
        assert_eq!(imported.source, expected, "{input:?}");
    }
}
