use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn a_nonbreaking_space_refuses_a_raw_format_tail() {
    let imported = Carve::new()
        .import_document(
            "a `x`{=html\u{a0}} b\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .unwrap();
    assert_eq!(imported.source, "a `x`{=html\u{a0}} b\n");
}
