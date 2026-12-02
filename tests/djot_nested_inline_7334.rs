use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn outer_inline_link_keeps_its_destination() {
    let result = Carve::new()
        .import_from(
            "[[a](u) b](v)",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(result.source, "[[a](u) b](v)\n");
}
