//! C2-W-059, C2-W-124: a line comment in a line of a line block is left out, and only it is reported (carve#8731).
use crate::tree_losses::{block, hard, text};
use carve::api::{Carve, Error, FormatOptions, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn comment(value: &str) -> Value {
    json!({"type": "comment", "form": "line", "value": value})
}

/// `line` in a line block below `host`, and the path of the content of that line.
fn hosted(host: &str, line: &Value) -> (Value, String) {
    let lines = block("line_block", &json!([block("line", line)]));
    let (root, depth) = match host {
        "quote" => (block("block_quote", &json!([lines])), 3),
        "div" => (block("div", &json!([lines])), 3),
        "item" => {
            let item = block("list_item", &json!([lines]));
            let marker = json!({"kind": "bullet", "char": "-"});
            (
                json!({"type": "list", "marker": marker, "spacing": "tight", "children": [item]}),
                4,
            )
        }
        _ => (lines, 2),
    };
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [root]});
    (tree, format!("{}/children/", "/children/0".repeat(depth)))
}

/// Each row: the host, the line, its source and the losses as the first letter of the code and the path below the line.
fn check_lines(rows: &[(&str, Value, &str, &[&str])]) -> Result<(), Error> {
    for (host, line, source, losses) in rows {
        let (tree, below) = hosted(host, line);
        let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
        let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        let found: Vec<_> = written
            .diagnostics
            .iter()
            .map(|entry| {
                let code = entry.code.to_string();
                let path = entry.path.as_deref().unwrap_or_default();
                format!(
                    "{} {}",
                    code.get(..1).unwrap_or_default(),
                    path.replacen(&below, "", 1)
                )
            })
            .collect();
        assert_eq!(
            (written.source.as_str(), found),
            (*source, losses.iter().map(ToString::to_string).collect()),
            "{line}"
        );
        assert_eq!(
            Carve::new().format(*source, &FormatOptions::default())?,
            *source
        );
    }
    Ok(())
}

#[test]
fn a_comment_beside_other_content_is_left_out() -> Result<(), Error> {
    check_lines(&[
        // A comment before a strong that its backslash escaped.
        (
            "document",
            json!([comment("x\\"), block("strong", &json!([text("a")]))]),
            "::: |\n*a*\n:::\n",
            &["s 0"],
        ),
        // A comment at the end of a strong.
        (
            "document",
            json!([
                text("a "),
                block("strong", &json!([text("b"), comment("x")]))
            ]),
            "::: |\na *b*\n:::\n",
            &["s 1/children/1"],
        ),
        // A comment before a text.
        (
            "document",
            json!([comment("x"), text("a")]),
            "::: |\na\n:::\n",
            &["s 0"],
        ),
        // A comment between two texts.
        (
            "document",
            json!([text("a"), comment("x"), text("b")]),
            "::: |\nab\n:::\n",
            &["s 1"],
        ),
        // Several comments beside a code span.
        (
            "document",
            json!([
                comment("x"),
                comment("y"),
                text("a"),
                comment("x"),
                json!({"type": "code", "value": "b"})
            ]),
            "::: |\na`b`\n:::\n",
            &["s 0", "s 1", "s 3"],
        ),
        // Comments in an emphasis and a link text.
        (
            "document",
            json!([
                block("emphasis", &json!([text("a"), comment("x")])),
                text(" "),
                json!({"type": "link", "href": "/u", "children": [comment("x"), text("b")]})
            ]),
            "::: |\n/a/ [b](/u)\n:::\n",
            &["s 0/children/1", "s 2/children/0"],
        ),
        // A comment in a span and one behind it.
        (
            "document",
            json!([
                json!({"type": "span", "attrs": {"classes": ["k"]}, "children": [comment("x\\"), text("a")]}),
                comment("x")
            ]),
            "::: |\n[a]{.k}\n:::\n",
            &["s 0/children/0", "s 1"],
        ),
        // A comment behind an escaped text.
        (
            "document",
            json!([
                text("*a*"),
                comment("x\\"),
                json!({"type": "code", "value": "b"})
            ]),
            "::: |\n\\*a*`b`\n:::\n",
            &["s 1"],
        ),
        // A comment between two blanks.
        (
            "document",
            json!([text("a "), comment("x"), text(" b")]),
            "::: |\na  b\n:::\n",
            &["s 1"],
        ),
    ])
}

#[test]
fn a_comment_is_left_out_where_nothing_stands_behind_it() -> Result<(), Error> {
    check_lines(&[
        // A comment alone.
        (
            "document",
            json!([comment("x")]),
            "::: |\n\n:::\n",
            &["s 0"],
        ),
        // A comment alone in a strong.
        (
            "document",
            json!([block("strong", &json!([comment("x")])), text("a")]),
            "::: |\na\n:::\n",
            &["s 0", "s 0/children/0"],
        ),
        // A comment behind a blank.
        (
            "document",
            json!([text("a "), comment("x")]),
            "::: |\na\n:::\n",
            &["s 1"],
        ),
        // A comment behind an empty text.
        (
            "document",
            json!([text(""), comment("x")]),
            "::: |\n\n:::\n",
            &["s 1"],
        ),
    ])
}

#[test]
fn a_comment_at_the_end_of_a_line_in_a_container_is_a_lazy_line() -> Result<(), Error> {
    check_lines(&[
        // A comment at the end of a line in a block quote.
        (
            "quote",
            json!([text("a"), comment("x")]),
            "> ::: |\n> a\n%% x\n> :::\n",
            &[],
        ),
        // Comments before, in and behind a strong in a block quote.
        (
            "quote",
            json!([
                comment("x\\"),
                block("strong", &json!([text("a"), comment("x")])),
                comment("y")
            ]),
            "> ::: |\n> *a*\n%% y\n> :::\n",
            &["s 0", "s 1/children/1"],
        ),
        // A comment at the end of a line in a list item.
        (
            "item",
            json!([text("a"), comment("x")]),
            "- ::: |\n  a\n%% x\n  :::\n",
            &[],
        ),
        // Comments before, in and behind a strong in a list item.
        (
            "item",
            json!([
                comment("x\\"),
                block("strong", &json!([text("a"), comment("x")])),
                comment("y")
            ]),
            "- ::: |\n  *a*\n%% y\n  :::\n",
            &["s 0", "s 1/children/1"],
        ),
        // A comment at the end of a line in a div.
        (
            "div",
            json!([text("a"), comment("x")]),
            "::::\n::: |\na\n:::\n::::\n",
            &["s 1"],
        ),
        // Comments before, in and behind a strong in a div.
        (
            "div",
            json!([
                comment("x\\"),
                block("strong", &json!([text("a"), comment("x")])),
                comment("y")
            ]),
            "::::\n::: |\n*a*\n:::\n::::\n",
            &["s 0", "s 1/children/1", "s 2"],
        ),
    ])
}

#[test]
fn a_lazy_line_follows_the_content_that_is_written() -> Result<(), Error> {
    check_lines(&[
        // A comment alone in a block quote.
        (
            "quote",
            json!([comment("x")]),
            "> ::: |\n>\n> :::\n",
            &["s 0"],
        ),
        // Two comments with a blank between them.
        (
            "quote",
            json!([text("a"), comment("x"), text(" "), comment("y")]),
            "> ::: |\n> a\n%% x\n%% y\n> :::\n",
            &[],
        ),
        // A comment at the end of small caps.
        (
            "quote",
            json!([block("small_caps", &json!([text("a "), comment("x")]))]),
            "> ::: |\n> a\n%% x\n> :::\n",
            &["s 0", "f 0/children/0/value"],
        ),
        // A blank before an emptied strong.
        (
            "quote",
            json!([
                text("a "),
                block("strong", &json!([comment("x")])),
                comment("y")
            ]),
            "> ::: |\n> a\n%% y\n> :::\n",
            &["f 0/value", "s 1", "s 1/children/0"],
        ),
        // A hard break before small caps.
        (
            "quote",
            json!([hard(), block("small_caps", &json!([comment("x")]))]),
            "> ::: |\n> \\\n%% x\n> :::\n",
            &["s 1"],
        ),
    ])
}
