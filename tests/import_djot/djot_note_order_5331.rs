use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn unreferenced_outer_note_precedes_its_nested_note() {
    let imported = Carve::new()
        .import_document(
            "[^n]: a\n\n  [^m]: x\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[^n]: a\n\n[^m]: x\n");
}
