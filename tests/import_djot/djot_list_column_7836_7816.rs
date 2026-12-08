//! A list ends at a line that is neither indented past its first item's marker nor a marker of
//! its style, and a tab counts one column, as in djot.js (carve#7836, carve#7816).
use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

#[test]
fn a_line_at_the_first_items_column_ends_the_list() {
    for (input, expected) in [
        (" - li\n- n\n\n\tx\n", "- li\n- n\n\nx\n"),
        (" - li\n- n\n\n x\n", "- li\n- n\n\nx\n"),
        ("  - li\n- * n\n  * o\n", "- li\n- - n\n\n\n\n- o\n"),
    ] {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

#[test]
fn a_line_past_the_first_items_column_stays_in_the_item() {
    assert_eq!(source(" - li\n- n\n\n  x\n"), "- li\n\n- n\n\n  x\n");
    assert_eq!(source(" - li\n- n\n - z\n"), "- li\n- n\n  \\- z\n");
}
