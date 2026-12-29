//! C2-W-016, C2-W-117: a lone CR that ends a written line is lost in every spelling, and each one is reported.
use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, row, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn paragraph(value: &str) -> Value {
    block("paragraph", &json!([text(value)]))
}

fn quote(blocks: &Value) -> Value {
    block("block_quote", blocks)
}

fn heading(value: &str) -> Value {
    json!({"type": "heading", "level": 2, "children": [text(value)]})
}

/// The group has no last text, so no text of it counts as its end.
#[test]
fn a_cr_in_a_group_that_ends_in_no_text_is_reported() -> Result<(), Error> {
    let broken = block("paragraph", &json!([text("b"), soft()]));
    let cr = [(FIELD, "/0/0/0/value")];
    check(
        &[quote(&json!([paragraph("a\r"), broken]))],
        "> a\r\n>\n> b\n",
        &[cr[0], (NODE, "/0/1/1")],
    )?;
    let rule = json!({"type": "thematic_break"});
    check(
        &[quote(&json!([paragraph("a\r"), rule]))],
        "> a\r\n>\n> ***\n",
        &cr,
    )?;
    let broken = block("paragraph", &json!([text("a\r"), soft()]));
    check(&[broken], "a\r\n", &[(FIELD, "/0/0/value"), (NODE, "/0/1")])
}

/// The line is written with its escape and parsed alone, and the CR at its end is still a loss of the document.
#[test]
fn a_cr_at_the_end_of_an_opened_line_is_reported() -> Result<(), Error> {
    check(
        &[paragraph("= a *b* [x](y)\r")],
        "\\= a \\*b* \\[x](y)\r\n",
        &[(FIELD, "/0/0/value")],
    )
}

/// The comparison stops at the paragraph of a soft break, in front of the CR.
#[test]
fn a_cr_behind_a_paragraph_of_a_soft_break_is_reported() -> Result<(), Error> {
    let empty = block("paragraph", &json!([soft()]));
    check(
        &[quote(&json!([empty, heading("a\r")]))],
        ">\n>\n> == a\r\n",
        &[(NODE, "/0/0/0"), (FIELD, "/0/1/0/value")],
    )?;
    let joined = block("paragraph", &json!([text("a"), text("a\r")]));
    check(
        &[quote(&json!([empty, joined]))],
        ">\n>\n> aa\r\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/1/0"), (FIELD, "/0/1/1/value")],
    )
}

#[test]
fn a_cr_in_or_behind_a_wrapper_of_two_breaks_is_reported() -> Result<(), Error> {
    let inside = block("strong", &json!([text("a\r"), soft(), soft()]));
    check(
        &[block("paragraph", &json!([inside]))],
        "{*a\r\n\n*}\n",
        &[(FIELD, "/0/0/0/value"), (NODE, "/0/0/2")],
    )?;
    let breaks = block("strong", &json!([soft(), soft()]));
    check(
        &[json!({"type": "heading", "level": 1, "children": [breaks, text("a\r")]})],
        "= {*\n\n  *}a\r\n",
        &[(NODE, "/0/0/1"), (FIELD, "/0/1/value")],
    )
}

#[test]
fn a_cr_behind_an_empty_text_of_its_run_is_reported() -> Result<(), Error> {
    let empty = block("paragraph", &json!([soft()]));
    let joined = block("paragraph", &json!([text(""), text("a\r")]));
    check(
        &[quote(&json!([empty, joined]))],
        ">\n>\n> a\r\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/1/0"), (FIELD, "/0/1/1/value")],
    )
}

/// The blanks trimmed in front of the CR do not move it to the end of the line.
#[test]
fn a_cr_that_reads_back_is_not_reported() -> Result<(), Error> {
    let empty = block("paragraph", &json!([soft()]));
    let joined = json!([text("a   \n"), text("b\r"), text(" x")]);
    check(
        &[quote(&json!([empty, block("paragraph", &joined)]))],
        ">\n>\n> a\n> b\r x\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/1/0")],
    )
}

/// The fallback stands for the children, so no CR of theirs is written.
#[test]
fn a_cr_in_unwritten_children_is_not_reported() -> Result<(), Error> {
    let hidden = extension(
        &json!([text("z\r"), soft(), text("c")]),
        &json!([text("f")]),
    );
    let breaks = block("strong", &json!([soft(), soft()]));
    check(
        &[json!({"type": "heading", "level": 1, "children": [hidden, breaks, text("b\r")]})],
        "= f{*\n\n  *}b\r\n",
        &[(NODE, "/0/0"), (NODE, "/0/1/1"), (FIELD, "/0/2/value")],
    )
}

/// A heading of a CR alone does not read back, which covers its text.
#[test]
fn a_lost_heading_covers_its_cr() -> Result<(), Error> {
    check(
        &[quote(&json!([heading("\r"), paragraph("b")]))],
        "> == \r\n>\n> b\n",
        &[(NODE, "/0/0")],
    )
}

/// A cell writes a soft break as a space, so no CR in front of it ends a line, also behind another loss.
#[test]
fn a_cr_in_front_of_a_soft_break_in_a_cell_is_kept() -> Result<(), Error> {
    let table = row(&[json!([text("a\r"), soft(), text("b")])]);
    let cell = "/0/0/0/0/1";
    check(
        std::slice::from_ref(&table),
        "| a\r b |\n",
        &[(NODE, &format!("/0{cell}"))],
    )?;
    // The CR at the end of the last line has the writer look for each CR that ends a line.
    let empty = block("paragraph", &json!([soft()]));
    check(
        &[quote(&json!([empty, table, paragraph("x\r")]))],
        ">\n>\n> | a\r b |\n>\n> x\r\n",
        &[
            (NODE, "/0/0/0"),
            (NODE, &format!("/0/1{cell}")),
            (FIELD, "/0/2/0/value"),
        ],
    )
}

/// Only what stands behind the CR in its run tells whether the CR ends the line.
#[test]
fn a_cr_inside_a_joined_run_is_reported_by_what_follows_it() -> Result<(), Error> {
    let empty = block("paragraph", &json!([soft()]));
    let first = [(NODE, "/0/0/0"), (NODE, "/0/1/0")];
    let lost = [first[0], first[1], (FIELD, "/0/1/1/value")];
    // The source keeps no mark of the small caps, so their soft break stands behind the CR.
    let lost_caps = [lost[0], lost[1], lost[2], (NODE, "/0/1/2")];
    let caps = block("small_caps", &json!([soft(), text("c")]));
    let braced = comment("braced", "x");
    let cases = [
        (
            json!([text("a"), text("a\r"), text("b "), soft(), text("c")]),
            "aa\rb\n> c",
            &first[..],
        ),
        (
            json!([text("a"), text("a\r"), text(" "), braced, soft(), text("c")]),
            "aa\r {% x %}\n> c",
            &first[..],
        ),
        (
            json!([text("a"), text("a\r"), text(" "), soft(), text("c")]),
            "aa\r\n> c",
            &lost[..],
        ),
        (
            json!([text("a "), text("a\r"), caps]),
            "a a\r\n> c",
            &lost_caps[..],
        ),
    ];
    for (content, written, losses) in cases {
        check(
            &[quote(&json!([empty, block("paragraph", &content)]))],
            &format!(">\n>\n> {written}\n"),
            losses,
        )?;
    }
    Ok(())
}

/// A line of a line block ends as a paragraph does, also behind another loss.
#[test]
fn a_cr_at_the_end_of_a_line_of_a_line_block_is_reported() -> Result<(), Error> {
    let empty = block("paragraph", &json!([soft()]));
    let line = |content: Value| block("line", &content);
    let lines = |content: Value| {
        block(
            "line_block",
            &json!([line(content), line(json!([text("b")]))]),
        )
    };
    check(
        &[quote(&json!([empty, lines(json!([text("a\r")]))]))],
        ">\n>\n> ::: |\n> a\r\n> b\n> :::\n",
        &[(NODE, "/0/0/0"), (FIELD, "/0/1/0/0/value")],
    )?;
    // A CR with text behind it in its line reads back.
    check(
        &[quote(&json!([empty, lines(json!([text("a\rc")]))]))],
        ">\n>\n> ::: |\n> a\rc\n> b\n> :::\n",
        &[(NODE, "/0/0/0")],
    )
}
