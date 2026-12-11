//! A hard break that ends its inline list is `<br>`, with an empty comment
//! when nothing visible stands before it, as carve-js writes it (carve-rs#5180,
//! carve-rs#5183).

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn lone_break_keeps_the_inline_sentinel() {
    for (source, expected) in [
        ("\\", "<br><!---->\n"),
        (" \\", "<br><!---->\n"),
        ("> \\", "> <br><!---->\n"),
        ("- \\", "- <br><!---->\n"),
        ("\\\n\n\\", "<br><!---->\n\n<br><!---->\n"),
        ("p\n\n\\\n\nq", "p\n\n<br><!---->\n\nq\n"),
    ] {
        assert_eq!(markdown(source), expected, "{source:?}");
    }
}

#[test]
fn term_keeps_its_final_break() {
    for (source, expected) in [
        (":: a\\\n: d", "**a<br>**\n\nd\n"),
        (":: \\\n: d", "**<br><!---->**\n\nd\n"),
        (":: a\\\n: d\n: e", "**a<br>**\n\nd\n\ne\n"),
        ("> :: a\\\n> : d", "> **a<br>**\n>\n> d\n"),
        ("- :: a\\\n  : d", "- **a<br>**\n\n  d\n"),
    ] {
        assert_eq!(markdown(source), expected, "{source:?}");
    }
}
