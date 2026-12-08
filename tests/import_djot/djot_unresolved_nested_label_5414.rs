use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn unresolved_label_with_a_link_keeps_its_suffix_once() {
    let imported = Carve::new()
        .import_document(
            "[text][[l](u) m] z\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "\\[text]\\[\\[l](u) m] z\n");
    assert!(imported.diagnostics.is_empty());
}

#[test]
fn nested_unresolved_label_keeps_following_attributes() {
    let imported = Carve::new()
        .import_document(
            "[text][[l](u) m]{#x}",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "\\[text]\\[\\[l](u) m]{#x}\n");
}
