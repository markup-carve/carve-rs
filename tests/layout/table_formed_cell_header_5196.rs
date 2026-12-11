//! carve-rs#5196: a cell a continuation row forms is a header only when the rest of its row is,
//! read after span resolution (C2-B-173, C2-B-176, C2-B-184).
use carve::api::{self, RenderOptions};

fn html(source: &str) -> String {
    api::render(source, &RenderOptions::default()).unwrap()
}

#[test]
fn a_blocked_first_column_mark_keeps_the_formed_cell_data() {
    assert_eq!(
        html("| < |= a |\n+ | | c |\n"),
        "<table>\n  <tbody>\n    <tr><td>&lt;</td><th scope=\"row\">a</th><td>c</td></tr>\n  </tbody>\n</table>"
    );
}

#[test]
fn a_row_span_mark_counts_as_data() {
    let out = html("|= a |= ^ |\n|= b |= ^ |\n+ | | c |\n");
    assert!(out.contains("<th scope=\"col\">b</th><td>c</td>"), "{out}");
}

#[test]
fn a_valid_column_span_mark_counts_as_its_header() {
    let out = html("|= x |\n|= a |= < |\n+ | | c |\n");
    assert!(!out.contains("<td>c</td>"), "{out}");
}
