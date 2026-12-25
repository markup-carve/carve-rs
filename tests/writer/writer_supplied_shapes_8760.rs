//! Supplied trees that keep their pair, a single blank line and the place of their loss (carve#8760).
use crate::tree_losses::{FIELD, NODE, block, check, hard, text};
use carve::api::Error;
use serde_json::{Value, json};

fn strong(children: &Value) -> Value {
    block("strong", children)
}

fn emphasis(children: &Value) -> Value {
    block("emphasis", children)
}

fn caps(children: &Value) -> Value {
    block("small_caps", children)
}

fn paragraph(children: &Value) -> Value {
    block("paragraph", children)
}

fn heading(children: &Value) -> Value {
    json!({"type": "heading", "level": 1, "children": children})
}

fn div(title: &Value) -> Value {
    json!({"type": "div", "title": title, "children": [paragraph(&json!([text("a")]))]})
}

fn lines(content: &[Value]) -> Value {
    let lines: Vec<_> = content.iter().map(|line| block("line", line)).collect();
    block("line_block", &json!(lines))
}

fn in_french(mut node: Value) -> Value {
    node["lang"] = json!("fr");
    node
}

fn key(value: &str) -> Value {
    json!({"type": "abbreviation", "namespace": "abbr", "key": value})
}

/// C2-W-117: the delimiters alone are text, so the pair is left out.
#[test]
fn a_pair_around_nothing_is_left_out() -> Result<(), Error> {
    let (a, b, z) = (text("a"), text("b"), paragraph(&json!([text("z")])));
    let empty = || strong(&json!([text("")]));
    for (blocks, source, lost) in [
        (vec![paragraph(&json!([a, empty(), b]))], "ab\n", "/0/1"),
        (
            vec![paragraph(&json!([
                a,
                emphasis(&json!([text(""), text("")])),
                b
            ]))],
            "ab\n",
            "/0/1",
        ),
        (
            vec![paragraph(&json!([
                a,
                strong(&json!([caps(&json!([]))])),
                b
            ]))],
            "ab\n",
            "/0/1",
        ),
        (
            vec![paragraph(&json!([
                a,
                empty(),
                block("delete", &json!([b]))
            ]))],
            "a{-b-}\n",
            "/0/1",
        ),
        (
            vec![heading(&json!([caps(&json!([empty()]))])), z.clone()],
            "z\n",
            "/0",
        ),
        (vec![heading(&json!([empty()])), z], "z\n", "/0"),
    ] {
        check(&blocks, source, &[(NODE, lost)])?;
    }
    Ok(())
}

#[test]
fn an_empty_title_loses_only_its_text() -> Result<(), Error> {
    check(
        &[div(&json!([text("")]))],
        "::: \"\"\na\n:::\n",
        &[(NODE, "/0/title/0")],
    )?;
    check(
        &[div(&json!([text(" ")]))],
        "::: \" \"\na\n:::\n",
        &[(FIELD, "/0/title/0/value")],
    )?;
    check(&[div(&json!([]))], "::: \"\"\na\n:::\n", &[])
}

/// C2-W-020: the line feed is the line ending of the leaf.
#[test]
fn a_text_that_ends_in_a_line_feed_adds_no_blank_line() -> Result<(), Error> {
    let (a, z) = (json!([text("a\n")]), paragraph(&json!([text("z")])));
    let lost = [(FIELD, "/0/0/value")];
    check(&[heading(&a), z.clone()], "= a\n\nz\n", &lost)?;
    check(&[paragraph(&a), z.clone()], "a\n\nz\n", &lost)?;
    let term = block("definition_term", &a);
    let content = json!([term, block("definition_description", &json!([z]))]);
    check(
        &[block("definition_list", &content)],
        ":: a\n: z\n",
        &[(FIELD, "/0/0/0/value")],
    )
}

/// C2-W-069, C2-I-055: a mark in a key would close the bare pair around it.
#[test]
fn a_pair_around_a_key_that_holds_its_mark_keeps_its_braces() -> Result<(), Error> {
    for (pair, source) in [
        (
            strong(&json!([in_french(key("x{*abc*}b*"))])),
            "{*x{*abc*}b*{:fr}*}\n",
        ),
        (strong(&json!([key("xb*")])), "{*xb**}\n"),
        (
            emphasis(&json!([in_french(key("x{/abc/}b/"))])),
            "{/x{/abc/}b/{:fr}/}\n",
        ),
        (strong(&json!([in_french(key("x"))])), "*x{:fr}*\n"),
    ] {
        check(&[paragraph(&json!([pair]))], source, &[(NODE, "/0/0/0")])?;
    }
    Ok(())
}

/// C2-W-124: the loss stands at the mark that did not read back.
#[test]
fn a_mark_over_two_lines_of_a_line_block_is_the_loss() -> Result<(), Error> {
    let ab = || strong(&json!([text("a\nb")]));
    check(
        &[lines(&[json!([ab()])])],
        "::: |\n*a\nb*\n:::\n",
        &[(NODE, "/0/0/0")],
    )?;
    check(
        &[lines(&[json!([emphasis(&json!([ab()]))])])],
        "::: |\n/*a\nb*/\n:::\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/0/0")],
    )?;
    let breaks = json!([block("underline", &json!([strong(&json!([])), hard()]))]);
    check(
        &[lines(&[breaks])],
        "::: |\n{_\\\n_}\n:::\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/0/0")],
    )?;
    let behind_line_feed = json!([
        text("a\nb"),
        strong(&json!([text("c\n"), hard(), text("d")]))
    ]);
    check(
        &[lines(&[behind_line_feed])],
        "::: |\na\nb{*c\n\\\nd*}\n:::\n",
        &[(FIELD, "/0/0/0/value"), (NODE, "/0/0/1")],
    )?;
    let beside = json!([text("a\nb"), emphasis(&json!([text("c\nd")]))]);
    check(
        &[lines(&[beside, json!([text("e")])])],
        "::: |\na\nb{/c\nd/}\ne\n:::\n",
        &[(FIELD, "/0/0/0/value"), (NODE, "/0/0/1")],
    )
}
