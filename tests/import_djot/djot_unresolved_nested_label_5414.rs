use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn unresolved_label_with_a_link_keeps_its_suffix_once() {
    let imported = Carve::new()
        .import_from(
            "[text][[l](u) m] z\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "\\[text]\\[\\[l](u) m] z\n");
    assert!(imported.diagnostics.is_empty());
}

#[test]
fn nested_unresolved_label_keeps_following_attributes() {
    let imported = Carve::new()
        .import_from(
            "[text][[l](u) m]{#x}",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "\\[text]\\[\\[l](u) m]{#x}\n");
}
