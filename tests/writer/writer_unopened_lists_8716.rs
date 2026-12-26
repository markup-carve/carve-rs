//! C2-B-067, C2-W-088, C2-W-117 (carve#8716): the texts in and behind a description list that no term opens, or behind a
//! blank line of their own paragraph, take the escapes that keep them text.
use crate::tree_losses::{FIELD, NODE, block, check, comment, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

const LIST: (&str, &str) = (NODE, "/0");
const TERM: (&str, &str) = (NODE, "/0/0");

fn paragraph(value: &str) -> Value {
    block("paragraph", &json!([text(value)]))
}

fn term(value: &str) -> Value {
    block("definition_term", &json!([text(value)]))
}

fn description(blocks: &[Value]) -> Value {
    block("definition_description", &json!(blocks))
}

fn described(value: &str) -> Value {
    description(&[paragraph(value)])
}

fn broken(value: &str, kind: &str) -> Value {
    let end = json!({"type": kind});
    description(&[block("paragraph", &json!([text(value), end]))])
}

fn list(entries: &[Value]) -> Value {
    block("definition_list", &json!(entries))
}

#[test]
fn a_list_without_a_first_term_keeps_its_texts() -> Result<(), Error> {
    for (value, escaped) in [
        ("*b*", "\\*b*"),
        ("# x", "# x"),
        ("b", "b"),
        ("b*", "b*"),
        ("[a](u)", "\\[a](u)"),
        ("^[n]", "^\\[n]"),
        ("-- y", "-\\- y"),
        ("{% c %}", "\\{% c %}"),
    ] {
        let one = format!(": {escaped}\n");
        check(&[list(&[described(value)])], &one, &[LIST])?;
        // The term opens the list, so a hash behind the marker would open a heading.
        let opened = format!(":: %%\n: {}\n", escaped.replace('#', "\\#"));
        check(&[list(&[term(""), described(value)])], &opened, &[TERM])?;
        let entries = [described(value), term(value), described(value)];
        let lines = format!(": {escaped}\n:: {escaped}\n: {escaped}\n");
        check(&[list(&entries)], &lines, &[LIST])?;
    }
    Ok(())
}

#[test]
fn a_text_behind_an_empty_heading_stays_text() -> Result<(), Error> {
    let heading = json!({"type": "heading", "level": 1, "children": [text("")]});
    let quote = block("block_quote", &json!([heading, paragraph("*b*")]));
    check(&[quote], "> \\*b*\n", &[TERM])
}

/// The next entry goes on the paragraph above it, whatever blank lines or lost breaks stand in that.
#[test]
fn a_line_behind_blank_lines_or_breaks_stays_text() -> Result<(), Error> {
    let next = || described("*b*");
    let trailing = [broken("x", "soft_break"), next()];
    let lost = [LIST, (NODE, "/0/0/0/1")];
    check(&[list(&trailing)], ": x\n: \\*b*\n", &lost)?;
    let led = block("paragraph", &json!([soft(), text("*c*")]));
    let entries = [description(&[paragraph("x"), led.clone()]), next()];
    let lost = [LIST, (NODE, "/0/0/1/0")];
    let lines = ": x\n\n\n  \\*c*\n: \\*b*\n";
    check(&[list(&entries)], lines, &lost)?;
    let quote = block("block_quote", &json!([led, paragraph("*z*")]));
    check(&[quote], ">\n> \\*c*\n>\n> \\*z*\n", &[(NODE, "/0/0/0")])?;
    let led = block("paragraph", &json!([soft(), text("[a](u)")]));
    let heading = json!({"type": "heading", "level": 1, "children": [text("")]});
    let entries = [term("*k*"), description(&[heading])];
    let lost = [(NODE, "/0/1"), (NODE, "/0/1/0"), (NODE, "/1/0")];
    let lines = ":: \\*k*\n: %%\n\n\n\\[a](u)\n";
    check(&[list(&entries), led], lines, &lost)
}

#[test]
fn a_comment_between_the_entries_keeps_its_value() -> Result<(), Error> {
    let entries = [comment("line", "c"), term(""), described("*b*")];
    let lost = [LIST, (FIELD, "/0/0/value"), (NODE, "/0/1")];
    check(&[list(&entries)], "%% c\n:: %%\n: \\*b*\n", &lost)?;
    check(&[list(&entries[..2])], "%% c\n:: %%\n", &lost)
}

/// The braced comment opens a paragraph that the next entry goes on.
#[test]
fn a_text_behind_a_braced_comment_keeps_its_escape() -> Result<(), Error> {
    let entries = [described("x"), comment("braced", "c"), described("*b*")];
    let lost = [LIST, (NODE, "/0/1")];
    check(&[list(&entries)], ": x\n\n{% c %}\n: \\*b*\n", &lost)
}

/// The heading mark behind the marker is text of the paragraph, so its content is one too.
#[test]
fn a_heading_of_an_unopened_list_is_read_as_a_line() -> Result<(), Error> {
    let heading = |value: &str| {
        description(&[json!({"type": "heading", "level": 2, "children": [text(value)]})])
    };
    let entries = [heading("*x*"), described("*b*")];
    let lines = ": == \\*x*\n: \\*b*\n";
    check(&[list(&entries)], lines, &[LIST])?;
    let blocks = [list(&[heading("x")]), paragraph("*b*")];
    check(&blocks, ": == x\n\n\\*b*\n", &[LIST])
}
