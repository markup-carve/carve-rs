use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

#[test]
fn blank_before_a_nested_start_item_keeps_list_tight() {
    // carve#7815 replaces the carve-rs#5572 loose reading.
    assert_eq!(imported("- a\n\n- - s\n- b\n"), "- a\n- - s\n- b\n");
    assert_eq!(imported("- a\n\n- 1. s\n- b\n"), "- a\n- . s\n- b\n");
}
