//! C2-W-067, C2-L-020 (carve-rs#5185): a cell's leading `{}` is text where the cell has no attributes, so the
//! continuation row keeps its recorded fragment.

use carve::api::{Carve, FormatOptions};

fn fmt(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap()
}

#[test]
fn a_text_brace_run_keeps_the_wrap() {
    assert_eq!(
        fmt("| a | b |\n| a | b |\n| ^ |{} c |\n+ more | d |\n"),
        "| a | b |\n| a more | b |\n| ^ | {} c |\n+ | d |\n"
    );
    assert_eq!(
        fmt("| x |{} c |\n+ more | d |\n"),
        "| x | {} c |\n+ more | d |\n"
    );
    assert_eq!(
        fmt("|{} c | x |\n+ d | more |\n"),
        "| {} c | x |\n+ d | more |\n"
    );
}

#[test]
fn an_attribute_block_still_leaves_the_content() {
    assert_eq!(
        fmt("| a | b |\n| ^ |{.c} c |\n+ more | d |\n"),
        "| a more | b |\n| ^ |{.c} c |\n+ | d |\n"
    );
}
