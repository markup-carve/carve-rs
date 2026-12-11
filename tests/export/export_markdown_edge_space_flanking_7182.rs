//! carve#7182: a mark whose edge spaces move outside its run is still checked for flanking.
//! Port of carve-js `test/export-markdown-edge-space-flanking-7182.test.ts`.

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
fn writes_the_html_element_where_the_run_does_not_flank() {
    check(&[
        ("a{~! ~}b", "a<del>!</del> b\n"),
        ("a{*! *}b", "a<strong>!</strong> b\n"),
        ("a{~ !~}b", "a <del>!</del>b\n"),
        ("a{* !*}b", "a <strong>!</strong>b\n"),
        ("ab{~<中 ~}.c", "ab<del><中</del> .c\n"),
    ]);
}

#[test]
fn keeps_the_markdown_run_where_it_flanks() {
    check(&[
        ("a{~b ~}c", "a~~b~~ c\n"),
        ("a {*!b *}c", "a **!b** c\n"),
        ("a{* b*}!", "a **b**!\n"),
    ]);
}
