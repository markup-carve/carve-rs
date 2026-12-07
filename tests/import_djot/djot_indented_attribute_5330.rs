use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn attribute_line_below_outer_width_ends_inner_paragraph() {
    let imported = Carve::new()
        .import_from(
            "1. a\n\n - li\n  {.c}\npara\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, ". a\n  - li\n    para\n");
}
