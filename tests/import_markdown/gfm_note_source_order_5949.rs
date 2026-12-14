use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn renamed_note_definitions_keep_source_order() {
    let input = "Body[^b\u{a0}%%] and [^a\u{a0}%%]\n\n[^a\u{a0}%%]: x\n\n[^b\u{a0}%%]: y\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap();
    assert_eq!(result.source, "Body[^1] and [^2]\n\n[^2]: x\n\n[^1]: y\n");
}
