//! C2-H-152: a column width is written as the decimal percentage of the
//! source, with no binary floating-point rest.

use carve::api::{Carve, FormatOptions, RenderOptions, extensions};

fn html(source: &str) -> String {
    Carve::new()
        .render(source, &RenderOptions::default())
        .unwrap()
}

fn column_widths(html: &str) -> Vec<&str> {
    html.lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("<col style=\"width: ")?
                .strip_suffix("%;\">")
        })
        .collect()
}

/// Widths of the source and the text carve-js writes for them.
const PRECISE: [(&str, &str); 10] = [
    ("0.07", "0.07"),
    ("030.50", "30.5"),
    ("33.3", "33.3"),
    ("57.14", "57.14"),
    ("99.99", "99.99"),
    ("30.000000000001", "30.000000000001"),
    ("0.000000000001", "0.000000000001"),
    // Exact ties at 16 digits: of two candidates, toPrecision takes the larger.
    ("50.003448486328125", "50.00344848632813"),
    ("50.007720947265625", "50.007720947265625"),
    // Two shortest spellings of one binary64 value are equally close.
    ("64.000030517578125", "64.00003051757812"),
];

#[test]
fn whole_percentages_are_written_as_in_the_source() {
    for n in 1..=100 {
        let source = format!("{{widths={n}}}\n| a |\n");
        assert_eq!(column_widths(&html(&source)), [n.to_string()]);
    }
}

#[test]
fn a_table_of_one_seven_percent_column() {
    assert_eq!(
        html("{widths=7}\n| a |\n"),
        "<table>\n  <colgroup>\n    <col style=\"width: 7%;\">\n  </colgroup>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn fractional_percentages_match_carve_js() {
    for (width, expected) in PRECISE {
        let source = format!("{{widths={width}}}\n| a |\n");
        assert_eq!(column_widths(&html(&source)), [expected]);
    }
}

#[test]
fn the_writer_spells_the_same_percentage() {
    for (width, expected) in PRECISE {
        let source = format!("{{widths={width}}}\n| a |\n");
        let written = Carve::new()
            .format(&source, &FormatOptions::default())
            .unwrap();
        assert_eq!(written, format!("{{widths={expected}}}\n| a |\n"));
    }
}

#[test]
fn a_list_table_writes_the_same_percentages() {
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    let html = carve
        .render(
            "{widths=\"7,28,29\"}\n::: list-table\n- - a\n  - b\n  - c\n:::\n",
            &RenderOptions::default(),
        )
        .unwrap();
    assert_eq!(column_widths(&html), ["7", "28", "29"]);
}

#[test]
fn a_width_that_underflows_to_zero_is_still_a_number() {
    let source = format!("{{widths=0.{}1}}\n| a |\n", "0".repeat(321));
    assert_eq!(column_widths(&html(&source)), ["0"]);
}
