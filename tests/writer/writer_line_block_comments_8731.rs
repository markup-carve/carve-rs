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

#[test]
fn a_node_that_writes_nothing_does_not_end_the_content() -> Result<(), Error> {
    check_lines(&[
        // A comment before an empty strong.
        (
            "quote",
            json!([text("a"), comment("x"), block("strong", &json!([]))]),
            "> ::: |\n> a\n%% x\n> :::\n",
            &["s 2"],
        ),
        // A comment before small caps that hold another one.
        (
            "quote",
            json!([
                text("a"),
                comment("x"),
                block("small_caps", &json!([comment("y")]))
            ]),
            "> ::: |\n> a\n%% x\n%% y\n> :::\n",
            &["s 2"],
        ),
        // A blank and an emptied node in small caps.
        (
            "quote",
            json!([block(
                "small_caps",
                &json!([text("a "), block("small_caps", &json!([comment("x")]))])
            )]),
            "> ::: |\n> a\n%% x\n> :::\n",
            &["s 0", "f 0/children/0/value", "s 0/children/1"],
        ),
        // An empty text with a language beside a comment.
        (
            "quote",
            json!([
                json!({"type": "text", "value": "", "lang": "fr"}),
                comment("x")
            ]),
            "> ::: |\n>\n> :::\n",
            &["f 0/lang", "s 1"],
        ),
        // A hard break before an emptied strong.
        (
            "quote",
            json!([
                text("a"),
                hard(),
                block("strong", &json!([comment("x")])),
                comment("y")
            ]),
            "> ::: |\n> a\\\n%% y\n> :::\n",
            &["s 2", "s 2/children/0"],
        ),
        // A hard break before small caps that hold an emptied strong.
        (
            "quote",
            json!([
                text("a"),
                hard(),
                block(
                    "small_caps",
                    &json!([block("strong", &json!([comment("x")]))])
                ),
                comment("y")
            ]),
            "> ::: |\n> a\\\n%% y\n> :::\n",
            &["s 2", "s 2/children/0", "s 2/children/0/children/0"],
        ),
    ])
}

/// C2-B-024: a line below an empty one is not lazy.
#[test]
fn a_comment_behind_an_empty_last_line_is_left_out() -> Result<(), Error> {
    let soft = json!({"type": "soft_break"});
    check_lines(&[
        (
            "quote",
            json!([text("a"), soft, comment("x")]),
            "> ::: |\n> a\n>\n> :::\n",
            &["s 1", "s 2"],
        ),
        (
            "item",
            json!([soft, comment("x"), comment("y")]),
            "- ::: |\n\n\n  :::\n",
            &["s 0", "s 1", "s 2"],
        ),
        // The emptied strong leaves a line of its own behind a break in small caps.
        (
            "quote",
            json!([
                text("a"),
                block(
                    "small_caps",
                    &json!([hard(), block("strong", &json!([comment("z")]))])
                ),
                comment("x")
            ]),
            "> ::: |\n> a\\\n>\n> :::\n",
            &["s 1", "s 1/children/1", "s 1/children/1/children/0", "s 2"],
        ),
    ])
}

/// The source of `children` in a document that declares `name`, and the paths of its losses.
fn written_with(name: &str, children: &Value) -> Result<(String, Vec<String>), Error> {
    let tree = json!({
        "type": "document", "astVersion": "3.0", "children": children,
        "extensions": [{"name": name, "version": "1", "required": false, "slots": []}],
    });
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths = written.diagnostics.iter().filter_map(|e| e.path.clone());
    Ok((written.source.to_string(), paths.collect()))
}

#[test]
fn a_comment_leaves_the_fallback_of_a_source_that_does_not_read_back() -> Result<(), Error> {
    let line = block("line", &json!([text("p"), comment("x"), text("q")]));
    let div = json!({
        "type": "block_extension", "name": "carve.div", "version": "1", "children": [],
        "source": {"form": "div", "name": "div", "body": "x  \n"},
        "fallback": [block("line_block", &json!([line]))],
    });
    let (source, losses) = written_with("carve.div", &json!([div]))?;
    assert_eq!(source, "::: |\npq\n:::\n");
    assert_eq!(
        losses,
        [
            "/extensions",
            "/children/0",
            "/children/0/fallback/0/children/0/children/1"
        ]
    );
    Ok(())
}

/// The second source does not open behind the comment of the first fallback, and opens once that comment is gone.
#[test]
fn a_source_behind_a_refused_one_is_read_again() -> Result<(), Error> {
    let wiki = |fallback: Value| {
        json!({
            "type": "inline_extension", "name": "carve.wiki", "version": "1", "children": [],
            "source": {"form": "inline", "name": "wiki", "body": "a"}, "fallback": fallback,
        })
    };
    for second in [json!([text("y")]), json!([text("y"), comment("z")])] {
        let nodes = json!([
            text("A"),
            wiki(json!([text("x "), comment("x")])),
            wiki(second)
        ]);
        let block = block("line_block", &json!([block("line", &nodes)]));
        let (source, losses) = written_with("carve.wiki", &json!([block]))?;
        assert_eq!(source, "::: |\nAx :wiki[a]\n:::\n");
        let first = "/children/0/children/0/children/1";
        assert_eq!(losses, [first.to_string(), format!("{first}/fallback/1")]);
    }
    Ok(())
}
