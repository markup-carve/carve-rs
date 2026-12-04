use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn a_nonbreaking_space_refuses_a_raw_format_tail() {
    let imported = Carve::new()
        .import_from(
            "a `x`{=html\u{a0}} b\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(imported.source, "a `x`{=html\u{a0}} b\n");
}
