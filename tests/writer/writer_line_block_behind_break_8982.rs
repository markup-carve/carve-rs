//! C2-W-088, C2-W-117: a line of a line block that is a bare colon run keeps its escape behind a paragraph that is lost as
//! blank lines (carve#8982).

use crate::tree_losses::{FIELD, NODE, block, check, comment, soft, text};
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

/// Lines of one CR and empty lines mix in a paragraph that takes no block, so the text behind it has no report.
#[test]
fn lines_of_one_cr_and_empty_lines_mix() -> Result<(), Error> {
    let broken = paragraph(&json!([soft()]));
    let after = paragraph(&json!([text("b")]));
    let mixed = paragraph(&json!([text("\r"), soft()]));
    check(
        &[block("block_quote", &json!([mixed, broken, after]))],
        "> \r\n>\n>\n>\n> b\n",
        &[(FIELD, "/0/0/0/value"), (NODE, "/0/0/1"), (NODE, "/0/1/0")],
    )
}

/// A break between two lines of CRs goes with the CR in front of it, and every other one is reported.
#[test]
fn a_colon_line_behind_mixed_blank_lines_keeps_its_escape() -> Result<(), Error> {
    let poem = lines(&["a", ":::", "b"]);
    let mixed = paragraph(&json!([text("\r"), soft(), soft(), text("\r")]));
    check(
        &[block("block_quote", &json!([mixed, poem]))],
        "> \r\n>\n> \r\n>\n> ::: |\n> a\n> \\:::\n> b\n> :::\n",
        &[
            (FIELD, "/0/0/0/value"),
            (NODE, "/0/0/2"),
            (FIELD, "/0/0/3/value"),
        ],
    )?;
    let mixed = paragraph(&json!([text("\r"), soft(), text(""), text("\r"), soft()]));
    check(
        &[block("block_quote", &json!([mixed, poem]))],
        "> \r\n> \r\n>\n> ::: |\n> a\n> \\:::\n> b\n> :::\n",
        &[
            (FIELD, "/0/0/0/value"),
            (FIELD, "/0/0/3/value"),
            (NODE, "/0/0/4"),
        ],
    )
}

/// C2-W-117: a repair of a line block shifts the blocks behind it in an earlier parse only, so they have no report.
#[test]
fn a_block_behind_a_repaired_line_block_has_no_report() -> Result<(), Error> {
    let cr = paragraph(&json!([text("\r")]));
    let poem = lines(&["a", ":::", "b"]);
    let heading = json!({"type": "heading", "level": 2, "children": [text("a")]});
    let item = paragraph(&json!([text("- a")]));
    let quote = block("block_quote", &json!([paragraph(&json!([text("a")]))]));
    let written = "::: |\na\n\\:::\nb\n:::\n";
    check(
        &[block("div", &json!([cr, item, poem, quote]))],
        &format!("::::\n\r\n\n\\- a\n\n{written}\n> a\n::::\n"),
        &[(FIELD, "/0/0/0/value")],
    )?;
    check(
        &[block("div", &json!([poem, cr, poem, heading]))],
        &format!("::::\n{written}\n\r\n\n{written}\n== a\n::::\n"),
        &[(FIELD, "/0/1/0/value")],
    )?;
    check(
        &[block("div", &json!([poem, poem, cr, heading]))],
        &format!("::::\n{written}\n{written}\n\r\n\n== a\n::::\n"),
        &[(FIELD, "/0/2/0/value")],
    )
}

/// C2-W-117: an empty text on a line without a CR has a report of its own, and one beside a CR goes with it.
#[test]
fn an_empty_text_on_a_line_without_a_cr_is_reported() -> Result<(), Error> {
    let after = paragraph(&json!([text("b")]));
    let mixed = paragraph(&json!([soft(), text("\r"), soft(), text(""), soft()]));
    check(
        &[block("block_quote", &json!([mixed, after]))],
        ">\n> \r\n>\n> b\n",
        &[
            (NODE, "/0/0/0"),
            (FIELD, "/0/0/1/value"),
            (NODE, "/0/0/2"),
            (NODE, "/0/0/3"),
            (NODE, "/0/0/4"),
        ],
    )?;
    let mixed = paragraph(&json!([text(""), text("\r"), soft(), text("")]));
    check(
        &[block("block_quote", &json!([mixed, after]))],
        "> \r\n>\n> b\n",
        &[(FIELD, "/0/0/1/value"), (NODE, "/0/0/2"), (NODE, "/0/0/3")],
    )
}

/// A bare `:::` closes the div in the first parse, which the lost paragraph behind it does not explain.
#[test]
fn a_colon_text_in_front_of_mixed_blank_lines_keeps_its_escape() -> Result<(), Error> {
    let colons = paragraph(&json!([text(":::")]));
    let mixed = paragraph(&json!([text("\r"), soft(), soft(), soft()]));
    let last = paragraph(&json!([soft(), soft(), text("\r")]));
    let inner = block("div", &json!([colons, mixed]));
    check(
        &[block("block_quote", &json!([inner, last]))],
        "> :::\n> \\:::\n>\n> \r\n> :::\n>\n>\n>\n> \r\n",
        &[
            (FIELD, "/0/0/1/0/value"),
            (NODE, "/0/0/1/1"),
            (NODE, "/0/0/1/2"),
            (NODE, "/0/0/1/3"),
            (NODE, "/0/1/0"),
            (NODE, "/0/1/1"),
            (FIELD, "/0/1/2/value"),
        ],
    )
}

/// C2-W-117: a lone CR takes no report from the empty line of a line block behind it.
#[test]
fn an_empty_line_behind_a_lone_cr_is_reported() -> Result<(), Error> {
    let cr = paragraph(&json!([text("\r")]));
    check(
        &[block("div", &json!([cr, lines(&["", "a"])]))],
        "::::\n\r\n\n::: |\n\na\n:::\n::::\n",
        &[(FIELD, "/0/0/0/value"), (NODE, "/0/1/0")],
    )
}

/// The blank lines in front of an unread `:::` do not explain that it closed the div.
#[test]
fn a_colon_text_behind_mixed_blank_lines_keeps_its_escape() -> Result<(), Error> {
    let first = paragraph(&json!([text("\r"), soft(), soft()]));
    let mixed = paragraph(&json!([soft(), soft(), text("\r")]));
    let empty = block(
        "block_quote",
        &json!([paragraph(&json!([text(""), soft()]))]),
    );
    let colons = paragraph(&json!([text(":::"), text("\r")]));
    let heading = json!({"type": "heading", "level": 2, "children": [text("a")]});
    let inner = block("div", &json!([mixed, empty, colons]));
    check(
        &[block("block_quote", &json!([first, heading, inner]))],
        "> \r\n>\n> == a\n>\n> :::\n>\n>\n> \r\n>\n> >\n>\n> \\:::\r\n> :::\n",
        &[
            (FIELD, "/0/0/0/value"),
            (NODE, "/0/0/1"),
            (NODE, "/0/0/2"),
            (NODE, "/0/2/0/0"),
            (NODE, "/0/2/0/1"),
            (FIELD, "/0/2/0/2/value"),
            (NODE, "/0/2/1/0/0"),
            (NODE, "/0/2/1/0/1"),
            (FIELD, "/0/2/2/1/value"),
        ],
    )
}

/// C2-W-117: a line block whose value is split names that value and not itself, whatever stands in front of it.
#[test]
fn a_line_block_behind_a_split_text_is_not_lost_as_a_whole() -> Result<(), Error> {
    for (value, written) in [(":::", "\\:::"), ("b", "b")] {
        let split = paragraph(&json!([text("a\n\n:::")]));
        let broken = paragraph(&json!([soft(), soft()]));
        let between = paragraph(&json!([text(value)]));
        let blocks = json!([split, broken, between, lines(&["a\n\nb"])]);
        let list = json!({"type": "list", "marker": {"char": "-", "kind": "bullet"},
            "spacing": "tight", "children": [block("list_item", &blocks)]});
        check(
            &[list],
            &format!("- a\n\n  \\:::\n\n\n\n  {written}\n\n  ::: |\n  a\n\n  b\n  :::\n"),
            &[
                (FIELD, "/0/0/0/0/value"),
                (NODE, "/0/0/1/0"),
                (NODE, "/0/0/1/1"),
                (FIELD, "/0/0/3/0/0/value"),
            ],
        )?;
    }
    Ok(())
}

/// C2-B-123: blanks in front of a colon run do not keep it from closing its line block.
#[test]
fn every_indented_colon_line_behind_a_cr_keeps_its_escape() -> Result<(), Error> {
    let cr = paragraph(&json!([text("\r")]));
    for blanks in [" ", "\t"] {
        let closer = format!("{blanks}:::");
        check(
            &[block(
                "block_quote",
                &json!([cr, lines(&[":::", &closer, &closer, "b"])]),
            )],
            &format!("> \r\n>\n> ::: |\n> \\:::\n> {blanks}\\:::\n> {blanks}\\:::\n> b\n> :::\n"),
            &[(FIELD, "/0/0/0/value")],
        )?;
    }
    Ok(())
}

/// A paragraph that starts with a CR and holds more is not the block of the CR in front of it.
#[test]
fn a_cr_in_front_of_content_is_not_the_lost_one() -> Result<(), Error> {
    let cr = paragraph(&json!([text("\r")]));
    let kept = paragraph(&json!([text("\r"), block("strong", &json!([text("a")]))]));
    check(
        &[block(
            "block_quote",
            &json!([cr, kept, lines(&[":::", "b"])]),
        )],
        "> \r\n>\n> \r*a*\n>\n> ::: |\n> \\:::\n> b\n> :::\n",
        &[(FIELD, "/0/0/0/value")],
    )
}

/// A paragraph of two CRs reads back as one CR, which is not the lost one in front of it.
#[test]
fn a_line_block_behind_two_crs_keeps_its_escape() -> Result<(), Error> {
    let cr = paragraph(&json!([text("\r")]));
    let two = paragraph(&json!([text("\r\r")]));
    let poem = lines(&[":::", "b"]);
    check(
        &[block("block_quote", &json!([cr, two, poem]))],
        "> \r\n>\n> \r\r\n>\n> ::: |\n> \\:::\n> b\n> :::\n",
        &[(FIELD, "/0/0/0/value"), (FIELD, "/0/1/0/value")],
    )?;
    let first = lines(&[":::", " :::", "b"]);
    check(
        &[block("block_quote", &json!([first, cr, two, poem]))],
        "> ::: |\n> \\:::\n>  \\:::\n> b\n> :::\n>\n> \r\n>\n> \r\r\n>\n> ::: |\n> \\:::\n> b\n> :::\n",
        &[(FIELD, "/0/1/0/value"), (FIELD, "/0/2/0/value")],
    )
}

/// C2-W-117: an empty paragraph in front leaves the report of a split text at its value.
#[test]
fn a_split_line_behind_an_empty_paragraph_names_its_value() -> Result<(), Error> {
    check(
        &[block(
            "block_quote",
            &json!([
                paragraph(&json!([text("")])),
                lines(&[":::"]),
                lines(&[":::", "a\nb"])
            ]),
        )],
        ">\n>\n> ::: |\n> \\:::\n> :::\n>\n> ::: |\n> \\:::\n> a\n> b\n> :::\n",
        &[(NODE, "/0/0/0"), (FIELD, "/0/2/1/0/value")],
    )
}

/// C2-B-123: a line that closes one line block early leaves the escapes of the blocks behind it.
#[test]
fn colon_lines_of_every_later_block_keep_their_escape() -> Result<(), Error> {
    let blocks = [
        lines(&[":::"]),
        lines(&[" :::", "a\n\nb"]),
        lines(&["::::"]),
    ];
    check(
        &[block("block_quote", &json!(blocks))],
        "> ::: |\n> \\:::\n> :::\n>\n> ::: |\n>  \\:::\n> a\n>\n> b\n> :::\n>\n> ::: |\n> \\::::\n> :::\n",
        &[(FIELD, "/0/1/1/0/value")],
    )
}

/// The blocks behind the closed one may stand in containers of their own.
#[test]
fn colon_lines_in_later_containers_keep_their_escape() -> Result<(), Error> {
    let blocks = [
        lines(&[":::", ":::"]),
        block("div", &json!([lines(&[":::", "a\nb"])])),
        block("div", &json!([lines(&[":::"])])),
    ];
    check(
        &[block("block_quote", &json!(blocks))],
        "> ::: |\n> \\:::\n> \\:::\n> :::\n>\n> ::::\n> ::: |\n> \\:::\n> a\n> b\n> :::\n> ::::\n>\n> ::::\n> ::: |\n> \\:::\n> :::\n> ::::\n",
        &[(FIELD, "/0/1/0/1/0/value")],
    )
}

/// C2-B-024: a lazy comment behind the colons stands on a line of its own, so the colons still close the block.
#[test]
fn a_colon_line_before_a_lazy_comment_keeps_its_escape() -> Result<(), Error> {
    let noted = |value: &str| {
        let first = json!([text(":::"), comment("line", " c")]);
        block(
            "line_block",
            &json!([block("line", &first), block("line", &json!([text(value)]))]),
        )
    };
    let blocks = [lines(&[":::", "::: |", ":::"]), noted("a\nb"), noted("x")];
    check(
        &[block("block_quote", &json!(blocks))],
        "> ::: |\n> \\:::\n> ::: |\n> \\:::\n> :::\n>\n> ::: |\n> \\:::\n%%  c\n> a\n> b\n> :::\n>\n> ::: |\n> \\:::\n%%  c\n> x\n> :::\n",
        &[(FIELD, "/0/1/1/0/value")],
    )
}

/// The line before the comment may stand in the block that closed early.
#[test]
fn a_lazy_comment_in_the_closed_block_hides_no_closer() -> Result<(), Error> {
    let noted = json!([text(":::"), comment("line", " c")]);
    let closed = block(
        "line_block",
        &json!([block("line", &json!([text(":::")])), block("line", &noted)]),
    );
    let inner = block("div", &json!([lines(&[":::"])]));
    let blocks = [
        block("div", &json!([closed, inner])),
        lines(&[":::", "a\nb"]),
    ];
    check(
        &[block("block_quote", &json!(blocks))],
        "> :::::\n> ::: |\n> \\:::\n> \\:::\n%%  c\n> :::\n>\n> ::::\n> ::: |\n> \\:::\n> :::\n> ::::\n> :::::\n>\n> ::: |\n> \\:::\n> a\n> b\n> :::\n",
        &[(FIELD, "/0/1/1/0/value")],
    )
}
