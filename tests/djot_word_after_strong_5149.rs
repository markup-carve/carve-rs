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
fn word_attributes_do_not_absorb_a_preceding_strong_span() {
    assert_eq!(source("*bold*{.x-}word{.c}\n"), "*bold*{.x-}[word]{.c}\n");
    assert_eq!(
        source("> *bold*{.x-}word{.c}\n"),
        "> *bold*{.x-}[word]{.c}\n"
    );
}
