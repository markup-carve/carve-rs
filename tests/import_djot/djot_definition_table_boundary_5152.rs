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
fn a_table_candidate_ends_a_definition_term() {
    assert_eq!(source(": term\n| a \\|\n"), ":: term\n: %%\n\n\\| a |\n");
    assert_eq!(source("- a\n| a \\|\n"), "- a\n\n\\| a |\n");
}
