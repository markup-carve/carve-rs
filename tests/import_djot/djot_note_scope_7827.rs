use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn note_calls_keep_attributes_when_definitions_move() {
    let input = "- [^n]: [^m]{role=inside}\n- after[^m]{role=outside}\n\n[^m]: note\n";
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(
        imported.source,
        "- %%\n- after[^m]{role=outside}\n\n[^n]: [^m]{role=inside}\n\n[^m]: note\n"
    );
    assert!(imported.diagnostics.is_empty());
}
