//! C2-W-022 (carve-rs#6353): at the end of a line a no-break space is written as U+00A0, whatever node holds it, and it is
//! reported.
use crate::tree_losses::{FIELD, NODE, block, check, extension, row, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn space() -> Value {
    json!({"type": "non_breaking_space"})
}

fn fallback(content: &Value) -> Value {
    extension(&json!([]), content)
}

fn caps(content: &Value) -> Value {
    block("small_caps", content)
}

fn list(term: &Value) -> Value {
    let a = block("paragraph", &json!([text("a")]));
    let description = block("definition_description", &json!([a]));
    block(
        "definition_list",
        &json!([block("definition_term", term), description]),
    )
}

#[test]
fn a_term_ends_in_the_space_of_a_fallback() -> Result<(), Error> {
    let term = json!([text("x"), fallback(&json!([space()]))]);
    check(
        &[list(&term)],
        ":: x\u{a0}\n: a\n",
        &[(NODE, "/0/0/1"), (NODE, "/0/0/1/fallback/0")],
    )
}

/// The term has no content on its first line, so the list reads as text and is lost too.
#[test]
fn a_term_of_a_break_and_a_space_loses_its_list() -> Result<(), Error> {
    let term = json!([fallback(&json!([soft(), space()]))]);
    let lost = [(NODE, "/0"), (NODE, "/0/0/0"), (NODE, "/0/0/0/fallback/1")];
    check(&[list(&term)], "::\n   \u{a0}\n: a\n", &lost)
}

#[test]
fn a_line_ends_in_the_space_of_an_unmarked_node() -> Result<(), Error> {
    let nested = caps(&json!([fallback(&json!([text("a"), space()]))]));
    for (node, lost) in [
        (space(), vec!["/0/0"]),
        (fallback(&json!([space()])), vec!["/0/0", "/0/0/fallback/0"]),
        (caps(&json!([space()])), vec!["/0/0", "/0/0/0"]),
    ] {
        let lost: Vec<_> = lost.into_iter().map(|path| (NODE, path)).collect();
        check(
            &[block("paragraph", &json!([node.clone()]))],
            "\u{a0}\n",
            &lost,
        )?;
        let content = json!([node, soft(), text("b")]);
        check(&[block("paragraph", &content)], "\u{a0}\nb\n", &lost)?;
    }
    let lost = [
        (NODE, "/0/0"),
        (NODE, "/0/0/0"),
        (NODE, "/0/0/0/fallback/1"),
    ];
    check(
        &[block("paragraph", &json!([nested, soft(), text("b")]))],
        "a\u{a0}\nb\n",
        &lost,
    )
}

/// Behind the node the line goes on, so the space keeps its backslash.
#[test]
fn a_space_before_more_content_keeps_its_spelling() -> Result<(), Error> {
    let content = json!([caps(&json!([text("a"), space()])), text("b")]);
    check(
        &[block("paragraph", &content)],
        "a\\ b\n",
        &[(NODE, "/0/0")],
    )
}

/// C2-I-002: the padding behind the space goes first, so a backslash would be a hard break.
#[test]
fn a_cell_ends_in_a_space() -> Result<(), Error> {
    check(
        &[row(&[json!([text("x"), space()])])],
        "| x\u{a0} |\n",
        &[(NODE, "/0/0/0/0/0/1")],
    )
}

/// C2-L-035: a soft break of a cell is a space, so the line goes on behind it.
#[test]
fn a_space_before_a_soft_break_of_a_cell_keeps_its_spelling() -> Result<(), Error> {
    let content = json!([text("x"), space(), soft(), text("y")]);
    check(
        &[row(&[content])],
        "| x\\  y |\n",
        &[(NODE, "/0/0/0/0/0/2")],
    )
}

/// An empty text behind the space ends no block of its own, so the space is the one loss.
#[test]
fn an_empty_text_behind_the_space_is_no_loss() -> Result<(), Error> {
    let content = json!([text("a"), space(), text("")]);
    check(
        &[block("paragraph", &content)],
        "a\u{a0}\n",
        &[(NODE, "/0/1")],
    )
}

/// C2-W-117: an empty text that joins no line end keeps its own report.
#[test]
fn an_empty_text_apart_from_the_space_is_reported() -> Result<(), Error> {
    let strong = |value| block("strong", &json!([text(value)]));
    let nodes = json!([strong("b"), text(""), strong("c"), space()]);
    check(
        &[block("paragraph", &nodes)],
        "*b*{*c*}\u{a0}\n",
        &[(FIELD, "/0/1/value"), (NODE, "/0/3")],
    )
}

/// C2-L-035: a soft break at the end of a cell is padding, so the space before it ends the cell.
#[test]
fn a_space_before_the_last_break_of_a_cell_ends_the_cell() -> Result<(), Error> {
    for (wrap, slot) in [(caps as fn(&Value) -> Value, ""), (fallback, "/fallback")] {
        let content = json!([wrap(&json!([text("a"), space(), soft()]))]);
        let node = "/0/0/0/0/0/0";
        check(
            &[row(&[content])],
            "| a\u{a0}  |\n",
            &[
                (NODE, node),
                (NODE, &format!("{node}{slot}/1")),
                (NODE, &format!("{node}{slot}/2")),
            ],
        )?;
    }
    Ok(())
}
