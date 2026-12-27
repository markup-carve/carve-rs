//! A lazy line leaves the containers of its paragraph open, so a block after it ends the paragraph.
//! The expected sources are those of carve-js.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn a_line_after_a_block_is_not_lazy() {
    for (input, expected) in [
        ("> - y\na\n> ***\nx\n", "> - y\n>   a\n>\n> ***\n\nx\n"),
        ("> - y\na\n> [r]: /x\nx\n", "> - y\n>   a\n\nx\n"),
        (
            "> - y\na\n> ::: w\nx\n",
            "> - y\n>   a\n>\n> ::: w\n>\n> :::\n\nx\n",
        ),
        ("> > y\na\n> ***\nx\n", "> > y\n> > a\n>\n> ***\n\nx\n"),
        ("> # y\na\n> {.k}\nx\n", "> = y\n>   a\n\nx\n"),
        ("- - y\na\n  ***\nx\n", "- - y\n    a\n\n  ***\n\nx\n"),
    ] {
        assert_eq!(source(input), expected, "{input}");
    }
}

#[test]
fn a_line_after_text_stays_lazy() {
    for (input, expected) in [
        ("> - y\na\nx\n", "> - y\n>   a\n>   x\n"),
        ("> - y\na\n> b\nx\n", "> - y\n>   a\n>   b\n>   x\n"),
    ] {
        assert_eq!(source(input), expected, "{input}");
    }
}
