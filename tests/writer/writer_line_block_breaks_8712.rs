//! Breaks inside a line of a line block that no source spells (carve#8712).
use crate::tree_losses::{NODE, block, check, hard, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn link(children: &Value) -> Value {
    json!({"type": "link", "href": "/u", "children": children})
}

fn lines(contents: &[Value]) -> Value {
    let lines: Vec<_> = contents.iter().map(|c| block("line", c)).collect();
    block("line_block", &json!(lines))
}

fn reported(paths: &[&'static str]) -> Vec<(&'static str, &'static str)> {
    paths.iter().map(|path| (NODE, *path)).collect()
}

/// CC-8964, CC-8966, C2-W-124: each mark around the break is reported with it, the line is not.
#[test]
fn every_mark_around_a_break_is_reported() -> Result<(), Error> {
    let broken = |mark: &str| block(mark, &json!([text("a"), soft(), text("b")]));
    check(
        &[lines(&[json!([broken("strong")]), json!([text("c")])])],
        "::: |\n*a\nb*\nc\n:::\n",
        &reported(&["/0/0/0", "/0/0/0/1"]),
    )?;
    check(
        &[lines(&[json!([link(&json!([
            text("k"),
            broken("strong")
        ]))])])],
        "::: |\n[k{*a\nb*}](/u)\n:::\n",
        &reported(&["/0/0/0", "/0/0/0/1", "/0/0/0/1/1"]),
    )?;
    let nested = block("emphasis", &json!([link(&json!([broken("strong")]))]));
    check(
        &[lines(&[json!([nested])])],
        "::: |\n/[*a\nb*](/u)/\n:::\n",
        &reported(&["/0/0/0", "/0/0/0/0", "/0/0/0/0/0", "/0/0/0/0/0/1"]),
    )
}

/// Behind a blank the hard break keeps its backslash and reads back, so only the mark that the line end cuts is lost.
#[test]
fn a_hard_break_that_keeps_its_backslash_is_not_reported() -> Result<(), Error> {
    for (value, source, losses) in [
        ("a", "::: |\n*a\nb*\nc\n:::\n", &["/0/0/0", "/0/0/0/1"][..]),
        ("a ", "::: |\n*a \\\nb*\nc\n:::\n", &["/0/0/0"]),
    ] {
        let strong = block("strong", &json!([text(value), hard(), text("b")]));
        check(
            &[lines(&[json!([strong]), json!([text("c")])])],
            source,
            &reported(losses),
        )?;
    }
    Ok(())
}

/// The brace of a comment is no blank, so the hard break behind it is a bare line end and lost.
#[test]
fn a_hard_break_behind_a_braced_comment_is_reported() -> Result<(), Error> {
    let comment = json!({"type": "comment", "form": "braced", "value": "hey"});
    let strong = block("strong", &json!([text("x"), comment, hard(), text("y")]));
    check(
        &[lines(&[json!([strong])])],
        "::: |\n*x{% hey %}\ny*\n:::\n",
        &reported(&["/0/0/0", "/0/0/0/2"]),
    )
}
