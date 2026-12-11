//! carve#7180: cmark-gfm 0.29 counts only ASCII punctuation and Unicode P, so a symbol beside a
//! run is a letter there; micromark tests one UTF-16 unit, so an astral symbol is a letter for it.
//! Port of carve-js `test/export-markdown-symbol-flanking-7180.test.ts`.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn md(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(md(source), *expected, "{source}");
    }
}

#[test]
fn writes_the_html_element_where_cmark_gfm_does_not_flank() {
    check(&[
        ("a→*!b*", "a→<strong>!b</strong>\n"),
        ("a😀*!b*", "a😀<strong>!b</strong>\n"),
        ("*b!*→a", "<strong>b!</strong>→a\n"),
        ("a+*¿b«*→c", "a+<strong>¿b«</strong>→c\n"),
        ("a±{~¿b中~}→c", "a±<del>¿b中</del>→c\n"),
    ]);
}

#[test]
fn writes_the_html_element_where_micromark_reads_the_astral_symbol_as_a_letter() {
    check(&[
        ("a😀*→b*", "a😀<strong>→b</strong>\n"),
        ("*b→*😀a", "<strong>b→</strong>😀a\n"),
    ]);
}

#[test]
fn keeps_the_markdown_run_where_every_reader_flanks() {
    check(&[
        ("a→*b*", "a→**b**\n"),
        ("a😀*b*", "a😀**b**\n"),
        ("a—*!b*", "a—**!b**\n"),
    ]);
}

#[test]
fn escapes_underscores_that_pair_for_a_commonmark_reader_past_an_astral_symbol() {
    assert_eq!(md("x«_¿y→_🎉z"), "x«\\_¿y→\\_🎉z\n");
}
