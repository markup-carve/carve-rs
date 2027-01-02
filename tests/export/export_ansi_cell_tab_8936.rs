//! carve#8936: a tab in a table cell of the ANSI export is one space (port of carve-js#7085).

use super::export_markdown_list_table_blocked_span_9012::core;
use carve::export::{self, AnsiExportOptions, ExportOptions};

fn boxed(source: &str) -> String {
    let mut options = AnsiExportOptions::default();
    options.use_colors = Some(false);
    export::to_ansi(&core(source), &options).unwrap().output
}

#[test]
fn writes_the_tab_as_one_space() {
    assert_eq!(
        boxed("| a\tb | c |\n| abcdefgh | z |\n"),
        "\
┌──────────┬───┐
│ a b      │ c │
│ abcdefgh │ z │
└──────────┴───┘
"
    );
}

#[test]
fn writes_each_tab_of_a_run_a_header_cell_and_a_code_span_as_one_space() {
    assert_eq!(
        boxed("|= a\t\tb |\n| `c\td` |\n"),
        "\
┌──────┐
│ a  b │
├──────┤
│ c d  │
└──────┘
"
    );
}

#[test]
fn writes_no_tab_in_a_colored_cell() {
    let colored = export::to_ansi(&core("| *a\tb* |\n"), &AnsiExportOptions::default()).unwrap();
    assert!(colored.output.contains("\u{1b}[1ma b\u{1b}[0m"));
}

#[test]
fn keeps_a_tab_outside_a_table_and_in_plain_text() {
    assert_eq!(boxed("a\tb\n"), "a\tb\n");
    let plain = export::to_plain_text(&core("| a\tb | c |\n"), &ExportOptions::default()).unwrap();
    assert_eq!(plain.output, "a\tb | c\n");
}
