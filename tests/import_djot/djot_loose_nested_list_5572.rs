use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

#[test]
fn blank_between_items_keeps_list_loose() {
    assert_eq!(imported("- a\n\n- - s\n- b\n"), "- a\n\n- - s\n\n- b\n");
    assert_eq!(imported("- a\n\n- 1. s\n- b\n"), "- a\n\n- . s\n\n- b\n");
}
