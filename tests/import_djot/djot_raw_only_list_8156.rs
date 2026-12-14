use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot imports")
        .source
}

#[test]
fn raw_only_list_paragraph_stays_inline() {
    assert_eq!(source("- `x`{=a_b}\n"), "- `x`{=a_b}\n");
    assert_eq!(source("- a\n- `x`{=a_b}\n"), "- a\n- `x`{=a_b}\n");
}
