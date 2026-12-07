use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn unreferenced_outer_note_precedes_its_nested_note() {
    let imported = Carve::new()
        .import_from(
            "[^n]: a\n\n  [^m]: x\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[^n]: a\n\n[^m]: x\n");
}
