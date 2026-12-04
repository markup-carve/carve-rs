use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn tab_after_bullet_keeps_bracket_text_literal() {
    assert_eq!(source("-\t[x]\n"), "- [x]\n");
    assert_eq!(source("-  -\t[x]\n"), "- - [x]\n");
    assert_eq!(source("- [x]\n"), "- [x] %%\n");
}
