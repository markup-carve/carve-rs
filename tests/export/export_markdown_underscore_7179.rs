//! Port of carve-js ab777cf8 (carve#7179): a literal underscore takes a
//! backslash only where another underscore of the inline text, escaped raw
//! HTML included, can pair with it as GFM emphasis.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn md(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn only_underscores_that_can_pair_are_escaped() {
    assert_eq!(md("a_. b_, (_c and d_)\n"), "a_. b_, (\\_c and d\\_)\n");
}

#[test]
fn autolink_domain_keeps_an_unpaired_underscore() {
    assert_eq!(
        md("*a@b_.c* and a@b_.c\n"),
        "**a<!---->@b_.c** and a<!---->@b_.c\n"
    );
}

#[test]
fn escaped_raw_html_joins_the_pairing() {
    assert_eq!(md("_foo `bar_`{=html}\n"), "\\_foo bar_\n");
    assert_eq!(md("`_foo`{=html} bar_\n"), "_foo bar\\_\n");
    assert_eq!(md("_foo `bar_`{=latex}\n"), "_foo\n");
}
