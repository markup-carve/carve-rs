//! Port of carve-rs 0.1.14 `tests/a_continuation_cell_past_the_last_column_is_a_new_cell.rs`,
//! `lint_reports_the_row_on_the_plus_line` (carve#7117), as carve-js ported it.

use carve::lint::{LintOptions, lint};

fn found(source: &str) -> Vec<(u32, String)> {
    lint(source, &LintOptions::default())
        .into_iter()
        .filter(|d| d.code == "table-row-cell-count")
        .map(|d| (d.pos.map_or(0, |p| p.start_offset), d.message))
        .collect()
}

#[test]
fn a_continuation_row_that_adds_a_cell_past_the_last_column_is_reported_from_its_plus_sign() {
    assert_eq!(
        found("| a | b |\n+ c | d | e |\n"),
        vec![(
            10,
            "This table row has 3 cells; the first row has 2. Add or remove a cell to match the table."
                .to_owned()
        )]
    );
    let quoted: Vec<u32> = found("> | a | b |\n> | c | d |\n> + e | f | g |\n")
        .into_iter()
        .map(|(start, _)| start)
        .collect();
    assert_eq!(quoted, vec![26]);
    assert_eq!(found("| a | b |\n+ c | d |\n"), vec![]);
}

#[test]
fn a_widened_first_row_and_a_narrower_later_row_are_both_reported() {
    let starts: Vec<u32> = found("| a | b c |\n+ | | x |\n| d | e |\n")
        .into_iter()
        .map(|(start, _)| start)
        .collect();
    assert_eq!(starts, vec![12, 22]);
}
