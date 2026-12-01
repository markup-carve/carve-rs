use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn an_image_after_an_empty_reference_is_a_separate_block() {
    let imported = Carve::new()
        .import_from(
            "[t][r]\n\n[direct](v)\n\n[r]:\n  ![a \n  ![b](x)](y)\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(imported.source, "[t]()\n\n[direct](v)\n\n![a \nb](y)\n");
}
