//! A pipe in a comment of a table cell takes a backslash, so the row keeps its cells (carve#8671).
use crate::tree_losses::{FIELD, check, comment, row, text};
use carve::api::Error;
use serde_json::json;

#[test]
fn a_pipe_in_a_comment_does_not_split_the_row() -> Result<(), Error> {
    let critic = json!({"type": "critic_comment", "value": "a|b"});
    for (node, source) in [
        (comment("braced", "a|b"), r"{% a\|b %}"),
        (comment("line", "a|b"), r"%% a\|b"),
        (comment("line", "|"), r"%% \|"),
        (comment("braced", "||"), r"{% \|\| %}"),
        (comment("line", r"a\\|b"), r"%% a\\\|b"),
        (critic, r"{#a\|b#}"),
    ] {
        check(
            &[row(&[json!([node]), json!([text("x")])])],
            &format!("| {source} | x |\n"),
            &[(FIELD, "/0/0/0/0/0/0/value")],
        )?;
    }
    Ok(())
}

#[test]
fn a_pipe_that_separates_no_cells_is_written_as_it_is() -> Result<(), Error> {
    for (value, source) in [(r"a\|b", r"{% a\|b %}"), ("`a|b`", "{% `a|b` %}")] {
        check(
            &[row(&[
                json!([comment("braced", value)]),
                json!([text("x")]),
            ])],
            &format!("| {source} | x |\n"),
            &[],
        )?;
    }
    Ok(())
}
