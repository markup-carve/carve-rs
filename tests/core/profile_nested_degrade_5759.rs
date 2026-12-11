//! carve-rs#5759: a block degraded inside a degraded block joins its text by
//! single spaces, a table row break included, and escapes it once (C2-H-165).

use carve::api::{self, Profile, RenderOptions};

fn html(input: &str, profile: Profile) -> String {
    let mut o = RenderOptions::default();
    o.profile = profile;
    api::render_with_diagnostics(input, &o).unwrap().html
}

#[test]
fn a_table_in_a_degraded_quote_breaks_rows_with_a_space() {
    let got = html("> |= A |= B |\n> | 1 | 2 |\n", Profile::Minimal);
    assert_eq!(got, "<p>&gt; A | B 1 | 2</p>");
}

#[test]
fn a_table_in_a_degraded_div_breaks_rows_with_a_space() {
    let got = html("::: div\n|= A |= B |\n| 1 | 2 |\n:::\n", Profile::Comment);
    assert_eq!(got, "<p>A | B 1 | 2</p>");
}

#[test]
fn an_entity_spelled_in_code_inside_a_degraded_quote_is_escaped_once() {
    let got = html("> a `&lt;` b\n", Profile::Minimal);
    assert_eq!(got, "<p>&gt; a &amp;lt; b</p>");
}

#[test]
fn a_degraded_table_on_its_own_keeps_its_row_breaks() {
    let got = html("|= A |= B |\n| 1 | 2 |\n", Profile::Minimal);
    assert_eq!(got, "<p>A | B<br>\n1 | 2</p>");
}
