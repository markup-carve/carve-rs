use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn collapsed_link_key_loss_names_the_field_without_an_article() {
    let result = Carve::new()
        .import_document("# A\n[[q][z]][]\n", &ImportOptions::new(ImportFormat::Djot))
        .unwrap();
    assert_eq!(result.source, "= A\n  [[q][z]][]\n");
    assert!(result.diagnostics.iter().any(|entry| {
        entry.code == "field-unspellable"
            && entry.message == "Carve source cannot spell field key of a link node here"
    }));
}
