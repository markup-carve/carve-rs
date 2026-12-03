//! carve#7527: GFM import of a comment behind a nested list.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_line_comment_goes_into_the_innermost_last_item() {
    let cases = [
        (
            "- a\n  - t\n\n<!-- tocstop -->\n\n# H\n",
            "- a\n  - t\n\n    %% tocstop\n\n= H\n",
        ),
        (
            "1. a\n   - t\n     - u\n<!-- c -->\n",
            ". a\n  - t\n    - u\n\n      %% c\n",
        ),
        (
            "> - a\n>   - t\n>\n>     <!-- c -->\n>\n> - z\n",
            "> - a\n>\n>   - t\n>\n>     %% c\n>\n> - z\n",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(import(input), expected, "{input}");
    }
}

#[test]
fn a_block_comment_stays_in_the_outer_item() {
    assert_eq!(
        import("- a\n  - t\n\n<!-- c\nd -->\n\n# H\n"),
        "- a\n  - t\n\n  %%%\n  c\n  d\n  %%%\n\n= H\n"
    );
}

#[test]
fn a_quoted_list_stays_loose_behind_a_nested_list() {
    assert_eq!(
        import("> - a\n>   - t\n>\n> - z\n"),
        "> - a\n>\n>   - t\n>\n> - z\n"
    );
}
