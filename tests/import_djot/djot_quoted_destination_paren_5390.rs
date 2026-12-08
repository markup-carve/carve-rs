use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn quoted_open_paren_stays_inside_link_destination() {
    let imported = Carve::new()
        .import_document("[t](a \"b(\")\n", &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[t](a%20%22b\\(%22)\n");
}

#[test]
fn unmatched_destination_quote_does_not_hide_the_link_close() {
    let imported = Carve::new()
        .import_document("[x](a \"b)\n", &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[x](a%20%22b)\n");
}

#[test]
fn quote_after_link_close_does_not_complete_destination_quote() {
    let imported = Carve::new()
        .import_document(
            "[x](a \"b) and \"ok\"\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[x](a%20%22b) and “ok”\n");
}

#[test]
fn unmatched_close_paren_ends_destination_before_later_quote() {
    let imported = Carve::new()
        .import_document("[x](a \"b)c\")\n", &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    assert_eq!(imported.source, "[x](a%20%22b)c“)\n");
}
