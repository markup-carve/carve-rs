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
fn a_bare_marker_is_a_tight_empty_item() {
    assert_eq!(source("- a\n-\n- c\n"), "- a\n- %%\n- c\n");
    assert_eq!(source("> - a\n> -\n> - c\n"), "> - a\n> - %%\n> - c\n");
}

#[test]
fn control_characters_do_not_start_list_items() {
    assert_eq!(source("-\u{000c}foo\n"), "-\u{000c}foo\n");
    assert_eq!(source("-\u{000b}foo\n"), "-\u{000b}foo\n");
}
