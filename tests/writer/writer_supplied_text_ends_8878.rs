//! Supplied texts that end in blanks or line feeds, empty pairs and titles, and the content of a lost ruby.
use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn paragraph(children: &Value) -> Value {
    block("paragraph", children)
}

fn strong(children: &Value) -> Value {
    block("strong", children)
}

/// C2-W-022: no blank stands before the line end that a supplied text holds.
#[test]
fn a_blank_before_a_line_feed_in_a_text_is_dropped() -> Result<(), Error> {
    let value = (FIELD, "/0/0/value");
    check(&[paragraph(&json!([text("b \nz")]))], "b\nz\n", &[value])?;
    check(&[paragraph(&json!([text("b\t\nz")]))], "b\nz\n", &[value])?;
    let inner = strong(&json!([text("b \nz")]));
    check(
        &[paragraph(&json!([inner]))],
        "*b\nz*\n",
        &[(FIELD, "/0/0/0/value")],
    )?;
    // Only the piece that holds the line feed is lost.
    check(
        &[paragraph(&json!([text("a "), text("b \nz"), text(" \nq")]))],
        "a b\nz\nq\n",
        &[(FIELD, "/0/1/value"), (FIELD, "/0/2/value")],
    )?;
    check(
        &[paragraph(&json!([text("a "), text("\nz")]))],
        "a\nz\n",
        &[(FIELD, "/0/1/value")],
    )
}

/// C2-W-020: a line feed that ends a text makes no second blank line.
#[test]
fn a_text_that_ends_in_a_line_feed_leaves_one_blank_line() -> Result<(), Error> {
    let z = paragraph(&json!([text("z")]));
    let value = [(FIELD, "/0/0/value")];
    let content = json!([text("a\n")]);
    check(&[paragraph(&content), z.clone()], "a\n\nz\n", &value)?;
    let heading = json!({"type": "heading", "level": 1, "children": content});
    check(&[heading, z], "= a\n\nz\n", &value)
}

/// C2-A-175: the text of a lost ruby takes the escapes of any other text.
#[test]
fn a_lost_ruby_escapes_its_text() -> Result<(), Error> {
    let ruby = |base: Value| {
        json!({"type": "ruby", "pairs": [
            {"type": "ruby_pair", "base": [base], "annotation": [text("y")]}]})
    };
    let lost = [(NODE, "/0/0")];
    check(
        &[paragraph(&json!([ruby(text("*b*"))]))],
        "\\*b*(y)\n",
        &lost,
    )?;
    let base = strong(&json!([text("b")]));
    check(&[paragraph(&json!([ruby(base)]))], "*b*(y)\n", &lost)
}

/// C2-W-117: the two delimiters of a pair without content are text, so the pair is left out.
#[test]
fn a_pair_that_writes_nothing_is_left_out() -> Result<(), Error> {
    for content in [
        json!([]),
        json!([text("")]),
        json!([text(""), block("small_caps", &json!([text("")]))]),
    ] {
        let empty = strong(&content);
        check(
            &[paragraph(&json!([text("a"), empty, text("b")]))],
            "ab\n",
            &[(NODE, "/0/1")],
        )?;
        check(
            &[paragraph(&json!([text("b "), empty, soft(), text("z")]))],
            "b\nz\n",
            &[(NODE, "/0/1")],
        )?;
    }
    Ok(())
}

/// C2-W-124: `""` reads back as a title without content, so only its empty text is lost.
#[test]
fn an_empty_title_reports_its_text() -> Result<(), Error> {
    let a = paragraph(&json!([text("a")]));
    let div = |title: Value| json!({"type": "div", "title": title, "children": [a]});
    let source = "::: \"\"\na\n:::\n";
    check(&[div(json!([]))], source, &[])?;
    check(&[div(json!([text("")]))], source, &[(NODE, "/0/title/0")])
}

/// C2-I-024: a line comment takes the closer of the pair, also where the value of the comment is a loss of its own.
#[test]
fn a_pair_whose_closer_a_comment_takes_is_reported() -> Result<(), Error> {
    let lost = (NODE, "/0/0");
    let value = (FIELD, "/0/0/0/value");
    for (content, source, behind) in [
        (json!([comment("line", "x ")]), "{* %% x*}\n", vec![]),
        (
            json!([comment("line", "x "), text("y")]),
            "{* %% xy*}\n",
            vec![(FIELD, "/0/0/1/value")],
        ),
        (
            json!([
                comment("line", "x "),
                extension(&json!([]), &json!([text("y")]))
            ]),
            "{* %% xy*}\n",
            vec![(NODE, "/0/0/1"), (FIELD, "/0/0/1/fallback/0/value")],
        ),
    ] {
        let losses = [vec![lost, value], behind].concat();
        check(&[paragraph(&json!([strong(&content)]))], source, &losses)?;
    }
    Ok(())
}
