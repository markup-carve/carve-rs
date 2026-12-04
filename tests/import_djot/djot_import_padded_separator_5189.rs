//! carve-rs#5189: djot.js reads a separator row only when its first cell starts right after the `|`.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds")
        .source
}

#[test]
fn a_padded_dash_row_stays_data() {
    assert_eq!(
        import("| A | B |\n| --- | --- |\n| x | y |\n"),
        "| A | B |\n| \u{2014} | \u{2014} |\n| x | y |\n"
    );
}

#[test]
fn padded_alignment_cells_in_a_quote_stay_data() {
    assert_eq!(
        import("> | A | B |\n> | :-- | --: |\n> | x | y |\n"),
        "> | A | B |\n> | :\u{2013} | \u{2013}: |\n> | x | y |\n"
    );
}

#[test]
fn padding_after_the_first_cell_still_separates() {
    assert_eq!(
        import("| A | B |\n|--- |  --- |\n| x | y |\n"),
        "|= A |= B |\n| x | y |\n"
    );
}
