//! A pipe in a comment of a table cell takes a backslash, so the row keeps its cells (carve#8671).
use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, row, soft, text};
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

#[test]
fn a_code_span_over_two_comments_protects_the_pipe() -> Result<(), Error> {
    let cell = json!([comment("braced", "`a"), comment("braced", "a|b`")]);
    check(
        &[row(&[cell, json!([text("x")])])],
        "| {% `a %}{% a|b` %} | x |\n",
        &[],
    )
}

#[test]
fn a_comment_in_an_unwritten_slot_takes_no_text() -> Result<(), Error> {
    let lost = extension(&json!([comment("line", "c")]), &json!([text("z")]));
    check(
        &[block("paragraph", &json!([lost, text(" *x*"), soft()]))],
        "z \\*x*\n",
        &[(NODE, "/0/0"), (NODE, "/0/2")],
    )
}
