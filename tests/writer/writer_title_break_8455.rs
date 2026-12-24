//! A hard break that ends a title is a backslash and one space (carve#8455).
use crate::tree_losses::{FIELD, NODE, block, check, comment, hard, soft, text};
use carve::api::{Carve, Error, FormatOptions, WriteOptions};
use serde_json::{Value, json};

fn div(title: &Value) -> Value {
    json!({"type": "div", "title": title, "children": [block("paragraph", &json!([text("a")]))]})
}

#[test]
fn a_last_hard_break_of_a_title_is_written() -> Result<(), Error> {
    let x = text("x");
    for (title, source) in [
        (json!([hard()]), r"\ "),
        (json!([x, hard()]), r"x\ "),
        (json!([text(r"x\"), hard()]), r"x\\\ "),
        (json!([text("x\""), hard()]), "x\\\"\\ "),
        (json!([block("strong", &json!([x])), hard()]), r"*x*\ "),
    ] {
        check(&[div(&title)], &format!("::: \"{source}\"\na\n:::\n"), &[])?;
    }
    let empty = json!([x, hard(), text("")]);
    check(
        &[div(&empty)],
        "::: \"x\\ \"\na\n:::\n",
        &[(NODE, "/0/title/2")],
    )?;
    let taken = json!([x, comment("line", "c"), hard()]);
    check(
        &[div(&taken)],
        "::: \"x %% c\\ \"\na\n:::\n",
        &[(FIELD, "/0/title/1/value"), (NODE, "/0/title/2")],
    )?;
    let mut classed = div(&json!([x, hard()]));
    classed["attrs"] = json!({"classes": ["hardbreaks"]});
    check(&[classed], "::: hardbreaks \"x\\ \"\na\n:::\n", &[])
}

#[test]
fn another_break_in_a_title_has_no_spelling() -> Result<(), Error> {
    let (x, y) = (text("x"), text("y"));
    for title in [
        json!([x, soft()]),
        json!([x, soft(), y]),
        json!([x, hard(), y]),
        json!([hard(), hard()]),
    ] {
        check(&[div(&title)], ":::\na\n:::\n", &[(FIELD, "/0/title")])?;
    }
    Ok(())
}

#[test]
fn format_keeps_the_break() -> Result<(), Error> {
    let carve = Carve::new();
    for blanks in [" ", "\t", "   "] {
        for normalize in [false, true] {
            let mut options = FormatOptions::default();
            options.normalize = normalize;
            let source = format!("::: \"\\{blanks}\"\na");
            let written = carve.format(&source, &options)?;
            assert_eq!(written, "::: \"\\ \"\na\n:::\n");
            assert_eq!(carve.format(&written, &options)?, written);
        }
    }
    let tree = carve.parse("::: \"\\ \"\na", &carve::api::ParseOptions::default())?;
    assert_eq!(
        carve.write(&tree, &WriteOptions::default())?,
        "::: \"\\ \"\na\n:::\n"
    );
    Ok(())
}
