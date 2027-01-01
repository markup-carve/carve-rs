//! C2-X-078: the Markdown export and the HTML renderer read the counts and `aligns` of a list table alike.

use super::export_markdown_list_table_blocked_span_9012::{claimed, codes, core, export};
use carve::api::{Carve, RenderOptions, extensions};

fn html(source: &str) -> String {
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    carve.render(source, &RenderOptions::default()).unwrap()
}

fn markdown(source: &str, expected: &str, losses: &[&str]) {
    for tree in [core(source), claimed(source)] {
        let result = export(&tree);
        assert_eq!(result.output, expected, "{source}");
        assert_eq!(codes(&result), losses, "{source}");
    }
}

/// No header or footer row and no header column, whatever the value looks like.
const NO_COUNTS: &[&str] = &[
    "\" 2 \"", "\" 1\"", "0x1", "0b1", "1.0", "1e0", "+1", "-1", "0", "\"\"", "x",
];

#[test]
fn a_count_that_is_not_digits_sets_nothing_in_html_and_markdown() {
    for count in NO_COUNTS {
        for key in ["header-rows", "footer-rows", "header-cols", "Header-Rows"] {
            let source = format!("{{{key}={count}}}\n::: list-table\n- - a\n- - ^\n:::\n");
            assert_eq!(
                html(&source),
                "<table>\n  <tbody>\n    <tr><td rowspan=\"2\">a</td></tr>\n    <tr></tr>\n  </tbody>\n</table>",
                "{source}"
            );
            markdown(
                &source,
                "|  |\n| --- |\n| a |\n|  |\n",
                &["table-span-flattened"],
            );
        }
    }
}

#[test]
fn a_count_past_the_rows_takes_them_all_in_html_and_markdown() {
    for count in ["2", "002", "10001", "99999999999999999999999"] {
        let source = format!("{{header-rows={count}}}\n::: list-table\n- - a\n- - ^\n:::\n");
        assert_eq!(
            html(&source),
            "<table>\n  <thead>\n    <tr><th scope=\"col\" rowspan=\"2\">a</th></tr>\n    <tr></tr>\n  </thead>\n</table>",
            "{source}"
        );
        markdown(
            &source,
            "| a |\n| --- |\n|  |\n",
            &["table-header-row-demoted", "table-span-flattened"],
        );
    }
}

#[test]
fn a_footer_count_ends_the_span_in_html_and_markdown() {
    let source = "{footer-rows=1}\n::: list-table\n- - a\n- - ^\n:::\n";
    assert!(html(source).contains("<tfoot>\n    <tr><td>^</td></tr>"));
    markdown(source, "|  |\n| --- |\n| a |\n| ^ |\n", &[]);
}

#[test]
fn an_aligns_list_with_a_bad_entry_sets_no_column() {
    for aligns in [
        "aligns=right,x",
        "Aligns=right,x",
        "aligns=Right",
        "Aligns=Right",
        "aligns=\"right,\"",
        "aligns=right,left,x",
        "aligns=\"\"",
    ] {
        let source = format!("{{{aligns}}}\n::: list-table\n- - a\n  - b\n:::\n");
        assert!(!html(&source).contains("text-align"), "{source}");
        markdown(&source, "|  |  |\n| --- | --- |\n| a | b |\n", &[]);
    }
}

#[test]
fn a_valid_aligns_list_sets_the_columns() {
    for (aligns, rule) in [
        ("aligns=right", "| ---: | --- |"),
        ("aligns=\" right , center\"", "| ---: | :---: |"),
        ("aligns=left,right,center", "| :--- | ---: |"),
    ] {
        let source = format!("{{{aligns}}}\n::: list-table\n- - a\n  - b\n:::\n");
        markdown(&source, &format!("|  |  |\n{rule}\n| a | b |\n"), &[]);
    }
}
