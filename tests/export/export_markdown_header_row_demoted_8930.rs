//! carve#8930: the Markdown export reports a demoted header row only for a row with a header cell or in the table head
//! (port of carve-js#7083).

use super::export_markdown_list_table_blocked_span_9012::{claimed, codes, core, export};

const SPAN: &str = "table-span-flattened";
const DEMOTED: &str = "table-header-row-demoted";

#[test]
fn reports_only_the_span_of_a_table_without_a_header_row() {
    let result = export(&core("| a |\n| ^ |\n"));
    assert_eq!(result.output, "|  |\n| --- |\n| a |\n|  |\n");
    assert_eq!(codes(&result), [SPAN]);
}

#[test]
fn reports_each_header_row_below_the_first_row() {
    let cases: [(&str, &[&str]); 8] = [
        ("| a | b |\n| ^ | ^ |\n", &[SPAN, SPAN]),
        ("|= a |\n| ^ |\n", &[]),
        ("|= a |\n|= ^ |\n", &[SPAN, DEMOTED]),
        ("| a |\n|= ^ |\n", &[SPAN]),
        ("|= a |\n|= b |\n", &[DEMOTED]),
        ("| a | b |\n|= c |= d |\n", &[DEMOTED]),
        ("| a | b |\n| ^ |= c |\n", &[SPAN, DEMOTED]),
        ("| a | b |\n|= c | < |\n", &[DEMOTED, SPAN]),
    ];
    for (source, expected) in cases {
        assert_eq!(codes(&export(&core(source))), expected, "{source}");
    }
}

/// A native span is reported at the cell that covers it, a list-table span at its mark, so the order differs.
#[test]
fn a_list_table_reports_what_its_native_table_reports() {
    let cases: [(&str, &str, &[&str]); 5] = [
        (
            "{header-rows=2}\n::: list-table\n- - a\n- - ^\n- - b\n:::\n",
            "|= a |\n|= ^ |\n| b |\n",
            &[DEMOTED, SPAN],
        ),
        (
            "{header-rows=2}\n::: list-table\n- - a\n- - ^\n:::\n",
            "|= a |\n|= ^ |\n",
            &[DEMOTED, SPAN],
        ),
        (
            "{header-rows=2}\n::: list-table\n- - a\n- - b\n- - c\n:::\n",
            "|= a |\n|= b |\n| c |\n",
            &[DEMOTED],
        ),
        (
            "{header-rows=1}\n::: list-table\n- - a\n- - b\n- - ^\n:::\n",
            "|= a |\n| b |\n| ^ |\n",
            &[SPAN],
        ),
        (
            "::: list-table\n- - a\n- - ^\n:::\n",
            "| a |\n| ^ |\n",
            &[SPAN],
        ),
    ];
    for (source, native, expected) in cases {
        let table = export(&core(native));
        for tree in [core(native), core(source), claimed(source)] {
            let result = export(&tree);
            let mut found = codes(&result);
            found.sort_unstable();
            assert_eq!(result.output, table.output, "{source}");
            assert_eq!(found, expected, "{source}");
        }
    }
}
