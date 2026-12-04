//! A caret paragraph after a quote or heading starts outside that block (carve#7600).
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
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
fn caret_paragraph_starts_after_a_quote_or_heading() {
    for (input, expected) in [
        ("> q\n^ cap\n", "> q\n\n\\^ cap\n"),
        ("# h\n^ cap\n", "= h\n\n\\^ cap\n"),
        ("> q\n^\tcap\n", "> q\n\n^\tcap\n"),
    ] {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

#[test]
fn table_still_takes_its_caret_caption() {
    assert_eq!(source("| a |\n|---|\n^ cap\n"), "|= a |\n^ cap\n");
}
