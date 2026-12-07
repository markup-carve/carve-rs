use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds")
        .source
}

#[test]
fn blank_between_items_keeps_list_loose() {
    assert_eq!(imported("- a\n\n- - s\n- b\n"), "- a\n\n- - s\n\n- b\n");
    assert_eq!(imported("- a\n\n- 1. s\n- b\n"), "- a\n\n- . s\n\n- b\n");
}
