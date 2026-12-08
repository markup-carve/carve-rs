use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn a_table_candidate_ends_a_definition_term() {
    assert_eq!(source(": term\n| a \\|\n"), ":: term\n: %%\n\n\\| a |\n");
    assert_eq!(source("- a\n| a \\|\n"), "- a\n\n\\| a |\n");
}
