use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn tab_after_bullet_keeps_bracket_text_literal() {
    assert_eq!(source("-\t[x]\n"), "- [x]\n");
    assert_eq!(source("-  -\t[x]\n"), "- - [x]\n");
    assert_eq!(source("- [x]\n"), "- [x] %%\n");
}
