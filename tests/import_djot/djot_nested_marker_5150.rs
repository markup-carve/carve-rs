use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn a_marker_run_inside_a_list_nests_empty_items() {
    assert_eq!(source("- a\n- - -\n-\n"), "- a\n- - - %%\n- %%\n");
    assert_eq!(source("- - -\n"), "***\n");
}
