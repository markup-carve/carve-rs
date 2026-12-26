//! C2-W-088, C2-W-117, C2-W-124 (carve-rs#6376): what stands beside a lost soft break, a blank line or a lost comment reads
//! back, or its loss is reported.
use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, row, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

/// A block, its source and its losses.
type Case<'a> = (Value, &'a str, &'a [(&'a str, &'a str)]);

const ESCAPED: &str = "[\\^\\{t\\=\\\"\\^\\[\\\"\\}\\^\\[a\\]]{.c}";

/// A span that reads back only with all of its punctuation escaped.
fn span() -> Value {
    json!({"type": "span", "attrs": {"classes": ["c"]}, "children": [text("^{t=\"^[\"}^[a]")]})
}

fn no_break_space() -> Value {
    json!({"type": "non_breaking_space"})
}

/// A strong whose text holds a backtick that closes a code span opened before it.
fn strong() -> Value {
    block("strong", &json!([text("g`")]))
}

fn caps(content: &Value) -> Value {
    block("small_caps", content)
}

fn paragraph(content: &Value) -> Value {
    block("paragraph", content)
}

fn heading(content: &Value) -> Value {
    json!({"type": "heading", "level": 1, "children": content})
}

/// A definition list whose term holds `content`, with one description.
fn term(content: &Value) -> Value {
    let a = block(
        "definition_description",
        &json!([paragraph(&json!([text("d")]))]),
    );
    block(
        "definition_list",
        &json!([block("definition_term", content), a]),
    )
}

fn item(content: &Value) -> Value {
    let item = block("list_item", &json!([paragraph(content)]));
    let marker = json!({"kind": "bullet", "char": "-"});
    json!({"type": "list", "marker": marker, "spacing": "tight", "children": [item]})
}

/// Checks the source of each block, in which `S` stands for the escaped span.
fn check_all(cases: &[Case<'_>]) -> Result<(), Error> {
    for (node, source, losses) in cases {
        let source = source.replace('S', ESCAPED);
        check(std::slice::from_ref(node), &source, losses)?;
    }
    Ok(())
}

/// Every place of a lost break: at an edge, behind a break, beside a blank text, a lost wrapper or a comment.
#[test]
fn a_span_beside_a_lost_break_reads_back() -> Result<(), Error> {
    let (s, b, z) = (span(), soft(), text("z"));
    let k = comment("braced", "k");
    check_all(&[
        (
            paragraph(&json!([text("x"), s, b])),
            "xS\n",
            &[(NODE, "/0/2")],
        ),
        (
            paragraph(&json!([text(" x"), s, b])),
            " xS\n",
            &[(FIELD, "/0/0/value"), (NODE, "/0/2")],
        ),
        (
            paragraph(&json!([b, text(" x"), s])),
            "\n xS\n",
            &[(NODE, "/0/0"), (FIELD, "/0/1/value")],
        ),
        (
            paragraph(&json!([text("a"), b, text(" "), b, text(" b"), s])),
            "a\n\n bS\n",
            &[(NODE, "/0/3"), (FIELD, "/0/4/value")],
        ),
        (
            paragraph(&json!([s, b, b, z])),
            "S\n\nz\n",
            &[(NODE, "/0/2")],
        ),
        (
            paragraph(&json!([b, b, s])),
            "\n\nS\n",
            &[(NODE, "/0/0"), (NODE, "/0/1")],
        ),
        (
            paragraph(&json!([s, b, text(" "), b])),
            "S\n",
            &[(NODE, "/0/1"), (NODE, "/0/3")],
        ),
        (
            paragraph(&json!([s, caps(&json!([b]))])),
            "S\n",
            &[(NODE, "/0/1"), (NODE, "/0/1/0")],
        ),
        (
            paragraph(&json!([s, extension(&json!([]), &json!([b])), b, z])),
            "S\n\nz\n",
            &[(NODE, "/0/1"), (NODE, "/0/2")],
        ),
        (
            paragraph(&json!([s, b, b, k, b, z])),
            "S\n\n{% k %}\nz\n",
            &[(NODE, "/0/2")],
        ),
        (
            paragraph(&json!([k, s, b])),
            "{% k %}S\n",
            &[(NODE, "/0/2")],
        ),
    ])
}

#[test]
fn a_span_beside_a_lost_break_reads_back_in_each_block() -> Result<(), Error> {
    let (s, b, z) = (span(), soft(), text("z"));
    let quote = |content: &Value| block("block_quote", &json!([paragraph(content)]));
    let (end, blank) = (json!([s, b]), json!([s, b, b, z]));
    check_all(&[
        (heading(&end), "= S\n", &[(NODE, "/0/1")]),
        (heading(&blank), "= S\n\n  z\n", &[(NODE, "/0/2")]),
        (quote(&end), "> S\n", &[(NODE, "/0/0/1")]),
        (quote(&blank), "> S\n>\n> z\n", &[(NODE, "/0/0/2")]),
        (item(&end), "- S\n", &[(NODE, "/0/0/0/1")]),
        (item(&blank), "- S\n\n  z\n", &[(NODE, "/0/0/0/2")]),
        (term(&end), ":: S\n: d\n", &[(NODE, "/0/0/1")]),
        (
            term(&blank),
            ":: S\n\n   z\n: d\n",
            &[(NODE, "/0/0/2"), (NODE, "/0/1")],
        ),
    ])
}

/// C2-B-067: a term with no text on the line of its marker opens no list, also where a lost wrapper holds that break.
#[test]
fn a_span_in_a_term_that_opens_no_list_reads_back() -> Result<(), Error> {
    let (s, b) = (span(), soft());
    let wrapped = caps(&json!([b, text("y")]));
    check_all(&[
        (term(&json!([b, s])), "::\n   S\n: d\n", &[(NODE, "/0")]),
        (
            term(&json!([wrapped, s])),
            "::\n   yS\n: d\n",
            &[(NODE, "/0"), (NODE, "/0/0/0")],
        ),
        (
            term(&json!([wrapped, b, b, text("z")])),
            "::\n   y\n\n   z\n: d\n",
            &[(NODE, "/0"), (NODE, "/0/0/0"), (NODE, "/0/0/2")],
        ),
    ])
}

/// The blank line of a term also ends its list where a lost wrapper holds a break of it.
#[test]
fn a_span_before_a_wrapped_blank_line_of_a_term_reads_back() -> Result<(), Error> {
    let (s, b, z) = (span(), soft(), text("z"));
    let (inner, outer) = (caps(&json!([b])), caps(&json!([s, b])));
    let source = ":: S\n\n   z\n: d\n";
    check_all(&[
        (
            term(&json!([s, b, inner, z])),
            source,
            &[(NODE, "/0/0/2"), (NODE, "/0/0/2/0"), (NODE, "/0/1")],
        ),
        (
            term(&json!([outer, b, z])),
            source,
            &[(NODE, "/0/0/0"), (NODE, "/0/0/1"), (NODE, "/0/1")],
        ),
        (
            term(&json!([s, b, text(" "), b, z])),
            source,
            &[(NODE, "/0/0/3"), (NODE, "/0/1")],
        ),
    ])
}

/// The line end stands in the text, which is reported for it.
#[test]
fn a_span_beside_a_line_end_of_a_text_reads_back() -> Result<(), Error> {
    let s = span();
    let cell = row(&[json!([s, text("a\nb")])]);
    check_all(&[
        (
            paragraph(&json!([s, text("\nb")])),
            "S\nb\n",
            &[(FIELD, "/0/1/value")],
        ),
        (
            paragraph(&json!([text("a\nb"), s])),
            "a\nbS\n",
            &[(FIELD, "/0/0/value")],
        ),
        (
            paragraph(&json!([s, text("b\n")])),
            "Sb\n",
            &[(FIELD, "/0/1/value")],
        ),
        (
            heading(&json!([s, text("\nb")])),
            "= S\n  b\n",
            &[(FIELD, "/0/1/value")],
        ),
        (cell, "| Sa b |\n", &[(FIELD, "/0/0/0/0/0/1/value")]),
    ])
}

#[test]
fn a_backtick_before_a_line_with_a_code_closer_is_escaped() -> Result<(), Error> {
    check_all(&[(
        paragraph(&json!([text(" `a` b"), soft(), strong()])),
        " \\`a\\` b\n*g`*\n",
        &[(FIELD, "/0/0/value")],
    )])
}

/// A backslash and a blank before a line end are a hard break, whatever node the line end stands in.
#[test]
fn a_no_break_space_before_a_line_end_is_written_as_the_character() -> Result<(), Error> {
    let (n, a) = (no_break_space(), text("a"));
    let feed = [(NODE, "/0/1"), (FIELD, "/0/2/value")];
    let wrapped = [(NODE, "/0/1"), (NODE, "/0/2"), (FIELD, "/0/2/0/value")];
    let caps_end = [(NODE, "/0/0"), (NODE, "/0/0/1"), (FIELD, "/0/1/value")];
    let cr = json!([caps(&json!([a, n])), text("\r"), soft(), text("b")]);
    check_all(&[
        (
            paragraph(&json!([a, n, text("\nb")])),
            "a\u{a0}\nb\n",
            &feed,
        ),
        (
            paragraph(&json!([a, n, text("\r\nb")])),
            "a\u{a0}\r\nb\n",
            &feed,
        ),
        (
            paragraph(&json!([a, n, text(" \nb")])),
            "a\u{a0}\nb\n",
            &feed,
        ),
        (
            paragraph(&json!([a, n, caps(&json!([text("\nb")]))])),
            "a\u{a0}\nb\n",
            &wrapped,
        ),
        (paragraph(&cr), "a\u{a0}\r\nb\n", &caps_end),
        (
            heading(&json!([a, n, text("\nb")])),
            "= a\u{a0}\n  b\n",
            &feed,
        ),
        // A lone CR ends no line, and a cell holds none.
        (paragraph(&json!([a, n, text("\rb")])), "a\\ \rb\n", &[]),
        (
            row(&[json!([a, n, text("\nb")])]),
            "| a\\  b |\n",
            &[(FIELD, "/0/0/0/0/0/2/value")],
        ),
    ])
}

/// C2-W-117: the breaks that open a heading are left out, so its marker has text behind it. C2-W-151: a text of blanks
/// before a line end is no loss.
#[test]
fn a_heading_keeps_its_text_behind_lost_breaks() -> Result<(), Error> {
    let (b, x) = (soft(), text("x"));
    check_all(&[
        (
            heading(&json!([text("\t"), b, b, x])),
            "= x\n",
            &[(NODE, "/0/1"), (NODE, "/0/2")],
        ),
        (heading(&json!([b, span()])), "= S\n", &[(NODE, "/0/0")]),
        (
            heading(&json!([caps(&json!([b])), span()])),
            "= S\n",
            &[(NODE, "/0/0")],
        ),
        (
            paragraph(&json!([text(" "), b, x])),
            "\nx\n",
            &[(NODE, "/0/1")],
        ),
    ])
}

/// Such a text opened the item with an empty line, and the item did not read back.
#[test]
fn a_text_of_one_line_end_opens_no_item() -> Result<(), Error> {
    for end in ["\n", "\r\n"] {
        check(
            &[item(&json!([text(end), text("b")]))],
            "- b\n",
            &[(FIELD, "/0/0/0/0/value")],
        )?;
    }
    Ok(())
}

/// A CR before the line feed is part of the line end (C2-B-010), so the breaks behind it are left out too.
#[test]
fn breaks_behind_a_text_of_cr_and_line_feed_are_left_out() -> Result<(), Error> {
    let (crlf, b) = (text("\r\n"), soft());
    let both = [(FIELD, "/0/0/0/0/value"), (FIELD, "/0/0/0/1/value")];
    check_all(&[
        (item(&json!([crlf, text("\nz")])), "- z\n", &both),
        (
            item(&json!([crlf, b, text("z")])),
            "- z\n",
            &[(FIELD, "/0/0/0/0/value"), (NODE, "/0/0/0/1")],
        ),
        (
            heading(&json!([crlf, text("\nz")])),
            "= z\n",
            &[(FIELD, "/0/0/value"), (FIELD, "/0/1/value")],
        ),
    ])
}

#[test]
fn an_empty_text_at_the_end_behind_a_blank_line_is_reported() -> Result<(), Error> {
    let (a, b, z) = (text("a"), soft(), text("z"));
    let content = json!([a, b, b, z, b, text("")]);
    check_all(&[(
        paragraph(&content),
        "a\n\nz\n",
        &[(NODE, "/0/2"), (NODE, "/0/4"), (NODE, "/0/5")],
    )])
}

/// A line comment behind a blank line is a block. The text behind it keeps all but the line end of the comment.
#[test]
fn a_text_behind_a_comment_behind_a_blank_line_is_compared() -> Result<(), Error> {
    let (a, b, z, k) = (text("a"), soft(), text("z"), comment("line", "k"));
    let lost = [(NODE, "/0/2"), (FIELD, "/0/4/value")];
    check_all(&[
        (
            paragraph(&json!([a, b, b, k, b, z])),
            "a\n\n%% k\nz\n",
            &[(NODE, "/0/2")],
        ),
        (
            paragraph(&json!([a, b, b, k, text("\nz"), b, z])),
            "a\n\n%% k\nz\nz\n",
            &lost,
        ),
        (
            paragraph(&json!([a, b, b, k, text("\nz"), span(), b, z])),
            "a\n\n%% k\nzS\nz\n",
            &lost,
        ),
        (
            paragraph(&json!([text("\nb"), span()])),
            "\nbS\n",
            &[(FIELD, "/0/0/value")],
        ),
    ])
}
