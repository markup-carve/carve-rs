//! C2-W-040: a container title is written from the inline writer's output,
//! and only a bare double quote takes one more backslash (carve-js#6035).

use carve::api::{self, FormatOptions, RenderOptions};

fn fmt(source: &str) -> String {
    api::Carve::default()
        .format(source, &FormatOptions::default())
        .unwrap()
}

#[test]
fn titles_with_backslashes_are_fixed_points() {
    for source in [
        "::: note \"a\\\\\"\nb\n:::\n",
        "::: note \"x --\\\\> y\"\nb\n:::\n",
        "::: note \"a\\\\\\\"b\"\nb\n:::\n",
        "::: note \"a \\\"q\\\" b\"\nb\n:::\n",
        "::: note \"`x\\\"y`\"\nb\n:::\n",
        "::: box \"c:\\dir\\\\\" [L]\nb\n:::\n",
        "> ::: tip \"end\\\\\"\n> b\n> :::\n",
        "- x\n\n  ::: \"a\\\\\"\n  b\n  :::\n",
    ] {
        assert_eq!(fmt(source), source, "{source:?}");
    }
}

#[test]
fn a_title_ending_in_a_backslash_keeps_one_backslash() {
    let html = api::render(
        &fmt("::: note \"a\\\\\"\nb\n:::\n"),
        &RenderOptions::default(),
    )
    .unwrap();
    assert!(html.contains("a\\"), "{html}");
    assert!(!html.contains("a\\\\"), "{html}");
}
