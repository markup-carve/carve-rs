//! C2-W-088, C2-W-117: a line of a line block that is a bare colon run keeps its escape behind a paragraph that is lost as
//! blank lines (carve#8982).

use crate::tree_losses::{FIELD, NODE, block, check, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn paragraph(content: &Value) -> Value {
    block("paragraph", content)
}

fn lines(values: &[&str]) -> Value {
    let lines: Vec<_> = (values.iter())
        .map(|value| block("line", &json!([text(value)])))
        .collect();
    block("line_block", &json!(lines))
}

#[test]
fn a_colon_line_keeps_its_escape_behind_a_lone_break() -> Result<(), Error> {
    let broken = paragraph(&json!([soft()]));
    let poem = lines(&["a", ":::", "b"]);
    let lost = [(NODE, "/0/0/0")];
    check(
        &[block("block_quote", &json!([broken, poem]))],
        ">\n>\n> ::: |\n> a\n> \\:::\n> b\n> :::\n",
        &lost,
    )?;
    check(
        &[block("div", &json!([broken, poem]))],
        "::::\n\n\n::: |\na\n\\:::\nb\n:::\n::::\n",
        &lost,
    )?;
    check(
        &[block("block_quote", &json!([poem]))],
        "> ::: |\n> a\n> \\:::\n> b\n> :::\n",
        &[],
    )
}

#[test]
fn each_colon_line_of_each_line_block_keeps_its_escape() -> Result<(), Error> {
    let broken = paragraph(&json!([soft()]));
    let colons = lines(&[":::", "b", "::::"]);
    check(
        &[block("block_quote", &json!([broken, colons]))],
        ">\n>\n> ::: |\n> \\:::\n> b\n> \\::::\n> :::\n",
        &[(NODE, "/0/0/0")],
    )?;
    // The paragraph behind the line block reads back, so it has no report.
    let end = paragraph(&json!([text("> q"), soft(), text("z")]));
    check(
        &[block("block_quote", &json!([broken, colons, end]))],
        ">\n>\n> ::: |\n> \\:::\n> b\n> \\::::\n> :::\n>\n> \\> q\n> z\n",
        &[(NODE, "/0/0/0")],
    )
}

#[test]
fn a_colon_line_keeps_its_escape_behind_lines_of_one_cr() -> Result<(), Error> {
    let poem = lines(&["a", ":::", "b"]);
    let one = paragraph(&json!([text("\r")]));
    check(
        &[block("block_quote", &json!([one, poem]))],
        "> \r\n>\n> ::: |\n> a\n> \\:::\n> b\n> :::\n",
        &[(FIELD, "/0/0/0/value")],
    )?;
    let two = paragraph(&json!([text("\r"), soft(), text("\r")]));
    check(
        &[block("block_quote", &json!([two, poem]))],
        "> \r\n> \r\n>\n> ::: |\n> a\n> \\:::\n> b\n> :::\n",
        &[(FIELD, "/0/0/0/value"), (FIELD, "/0/0/2/value")],
    )
}

/// A paragraph of blank lines at the end meets no block of the parse, and each break of it is reported.
#[test]
fn a_lone_break_behind_a_line_block_is_reported_alone() -> Result<(), Error> {
    let broken = paragraph(&json!([text(""), soft()]));
    check(
        &[block("block_quote", &json!([lines(&["a", ":::"]), broken]))],
        "> ::: |\n> a\n> \\:::\n> :::\n>\n>\n",
        &[(NODE, "/0/1/0"), (NODE, "/0/1/1")],
    )
}

/// C2-W-117: an empty text does not read back, wherever it stands among the breaks.
#[test]
fn an_empty_text_between_two_breaks_is_reported() -> Result<(), Error> {
    let broken = paragraph(&json!([soft(), text(""), soft()]));
    let after = paragraph(&json!([text("a")]));
    check(
        &[block("block_quote", &json!([broken, after]))],
        ">\n>\n> a\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1"), (NODE, "/0/0/2")],
    )
}

/// A paragraph of an empty text takes no block either, so the text behind it reads back and has no report.
#[test]
fn an_empty_paragraph_before_a_blank_one_leaves_the_next_text_unreported() -> Result<(), Error> {
    let empty = paragraph(&json!([text("")]));
    let broken = paragraph(&json!([soft()]));
    let cr = paragraph(&json!([text("\r")]));
    let after = paragraph(&json!([text("b")]));
    check(
        &[block("block_quote", &json!([empty, broken, after]))],
        ">\n>\n>\n>\n> b\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/1/0")],
    )?;
    check(
        &[block("block_quote", &json!([empty, cr, after]))],
        ">\n>\n> \r\n>\n> b\n",
        &[(NODE, "/0/0/0"), (FIELD, "/0/1/0/value")],
    )?;
    check(
        &[block("block_quote", &json!([empty, after]))],
        ">\n>\n> b\n",
        &[(NODE, "/0/0/0")],
    )
}

/// A `:::` that closes the line block early leaves more blocks in the parse than in the tree, and the lines of CRs still
/// take none of them.
#[test]
fn a_colon_line_behind_lines_of_cr_and_a_text_keeps_its_escape() -> Result<(), Error> {
    let broken = paragraph(&json!([soft()]));
    let one = paragraph(&json!([text("\r")]));
    let two = paragraph(&json!([text("\r"), soft(), text("\r")]));
    let after = paragraph(&json!([text("a")]));
    let poem = lines(&[":::", "b"]);
    check(
        &[block("block_quote", &json!([one, broken, after, poem]))],
        "> \r\n>\n>\n>\n> a\n>\n> ::: |\n> \\:::\n> b\n> :::\n",
        &[(FIELD, "/0/0/0/value"), (NODE, "/0/1/0")],
    )?;
    check(
        &[block("block_quote", &json!([broken, two, after, poem]))],
        ">\n>\n> \r\n> \r\n>\n> a\n>\n> ::: |\n> \\:::\n> b\n> :::\n",
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/0/value"),
            (FIELD, "/0/1/2/value"),
        ],
    )?;
    // The text behind a CR of its own is no such line.
    let glued = paragraph(&json!([text("\ra")]));
    check(
        &[block("block_quote", &json!([broken, one, glued, poem]))],
        ">\n>\n> \r\n>\n> \ra\n>\n> ::: |\n> \\:::\n> b\n> :::\n",
        &[(NODE, "/0/0/0"), (FIELD, "/0/1/0/value")],
    )
}
