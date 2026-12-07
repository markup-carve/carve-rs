use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn quoted_open_paren_stays_inside_link_destination() {
    let imported = Carve::new()
        .import_from(
            "[t](a \"b(\")\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[t](a%20%22b\\(%22)\n");
}
