//! Spellings and losses at the end of a line, of a pair and of a snippet, where the node there has no written form.

use serde_json::{Value, json};

type Checked = Result<(), Box<dyn std::error::Error>>;

const FIELD: &str = "field-unspellable";
const STRUCTURE: &str = "structure-unspellable";

fn call(request: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let mut reply: Value = serde_json::from_str(&carve::api::json::call(&request.to_string()))?;
    let ok = reply.get_mut("ok").map(Value::take);
    ok.ok_or_else(|| format!("{request}\n{reply}").into())
}

/// Compares the output and the `(code, path)` of each diagnostic of `request`.
fn check(request: &Value, source: &str, losses: &[(&str, &str)]) -> Checked {
    let ok = call(request)?;
    let written = ok.get("source").or_else(|| ok.get("output"));
    assert_eq!(written.and_then(Value::as_str), Some(source), "{request}");
    let field = |d: &Value, name| d.get(name).and_then(Value::as_str).map(str::to_owned);
    let found: Vec<_> = ok
        .get("diagnostics")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|d| (field(d, "code"), field(d, "path")))
        .collect();
    let expected: Vec<_> = losses
        .iter()
        .map(|&(code, path)| (Some(code.to_owned()), Some(path.to_owned())))
        .collect();
    assert_eq!(found, expected, "{request}");
    Ok(())
}

fn written(blocks: &Value, source: &str, losses: &[(&str, &str)]) -> Checked {
    let mut tree = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    if blocks.to_string().contains("\"x.w\"")
        && let Some(tree) = tree.as_object_mut()
    {
        tree.insert(
            "extensions".into(),
            json!([{"name": "x.w", "version": "1.0", "required": false, "slots": []}]),
        );
    }
    let request = json!({"call": "writeWithDiagnostics", "tree": tree, "options": {}});
    check(&request, source, losses)
}

fn formatted(source: &str, expected: &str) -> Checked {
    let request = json!({"call": "formatWithDiagnostics", "source": source, "options": {}});
    check(&request, expected, &[])
}

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

fn node(kind: &str, children: &[Value]) -> Value {
    json!({"type": kind, "children": children})
}

fn comment(value: &str) -> Value {
    json!({"type": "comment", "form": "line", "value": value})
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn soft() -> Value {
    json!({"type": "soft_break"})
}

fn hard() -> Value {
    json!({"type": "hard_break"})
}

fn paragraph(children: &[Value]) -> Value {
    node("paragraph", children)
}

/// The types and names of the blocks that `source` parses to with the standard matchers of details and spoiler.
fn claimed(source: &str) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let ok = call(&json!({
        "call": "parse",
        "source": source,
        "options": {"extensions": ["carve.details", "carve.spoilerBlock"]},
    }))?;
    let blocks = ok.pointer("/tree/children").and_then(Value::as_array);
    Ok(blocks.ok_or("no blocks")?.clone())
}

fn source_body(block: Option<&Value>) -> Option<&str> {
    block?.pointer("/source/body")?.as_str()
}

/// carve#8629, C2-X-026: a reference to a heading outside the div is resolved in the document, so the div is claimed.
#[test]
fn a_div_that_refers_to_a_heading_outside_is_claimed() -> Checked {
    for (body, heading) in [
        ("[see][Hello]\n", "= Hello\n\n"),
        ("[Hello][]\n", "= Hello\n\n"),
        ("[see][Hello]\n", "{#x}\n= Hello\n\n"),
    ] {
        let blocks = claimed(&format!("{heading}::: details\n{body}:::\n"))?;
        assert_eq!(source_body(blocks.last()), Some(body), "{blocks:?}");
    }
    Ok(())
}

/// carve#8629, C2-A-068: `hardbreaks` counts at any place among the classes, so the body of a named or titled div holds
/// hard breaks. C2-W-081: a div with a name keeps it on its opener in the body too.
#[test]
fn a_named_div_with_hard_breaks_is_claimed_with_its_body() -> Checked {
    let blocks = claimed(":::: spoiler\n{.hardbreaks}\n::: details\na\nb\n:::\n::::\n")?;
    assert_eq!(
        source_body(blocks.first()),
        Some("{.hardbreaks}\n::: details\na\\\nb\n:::\n")
    );
    let blocks = claimed("{.hardbreaks}\n::: spoiler \"t\"\na\nb\n:::\n")?;
    assert_eq!(source_body(blocks.first()), Some("a\\\nb\n"));
    // A comment would take the backslash.
    let blocks = claimed("{.hardbreaks}\n::: spoiler \"t\"\na %% hi\nb\n:::\n")?;
    assert_eq!(source_body(blocks.first()), Some("a %% hi\nb\n"));
    for opener in ["::: box", "::: box \"t\"", "::: box [g]"] {
        formatted(
            &format!("{{.hardbreaks}}\n{opener}\na\nb\n:::\n"),
            &format!("{{.hardbreaks}}\n{opener}\na\\\nb\n:::\n"),
        )?;
    }
    Ok(())
}

/// carve#8629, C2-X-023: the class above a claimed div decides how its body reads back, so `fmt` keeps the div.
#[test]
fn a_claimed_div_with_hard_breaks_keeps_its_source() -> Checked {
    for (opener, body, kept) in [
        ("spoiler", "a\nb", "a\\\nb"),
        ("spoiler", "a %% hi\nb", "a %% hi\nb"),
        ("details", "a\nb", "a\\\nb"),
        ("spoiler \"t\"", "a\nb", "a\\\nb"),
        ("spoiler \"t\"", "a %% hi\nb", "a %% hi\nb"),
    ] {
        let source = |body| format!("{{.hardbreaks}}\n::: {opener}\n{body}\n:::\n");
        let options = json!({"extensions": ["carve.details", "carve.spoiler"]});
        let request =
            json!({"call": "formatWithDiagnostics", "source": source(body), "options": options});
        check(&request, &source(kept), &[])?;
    }
    // C2-W-079: the body of the outer div is written in the class form, so a line in it ends with a backslash.
    let nest = |end| {
        format!(
            "{{.hardbreaks}}\n:::: details\n{{.hardbreaks}}\n::: box \"t\"\na{end}\nb\n:::\n::::\n"
        )
    };
    let options = json!({"extensions": ["carve.details", "carve.spoiler"]});
    let request = json!({"call": "formatWithDiagnostics", "source": nest(""), "options": options});
    check(&request, &nest("\\"), &[])
}

/// carve#8637, C2-B-024: a line comment takes the rest of its line, so the pair around it, the comment and each node
/// behind it on that line are reported.
#[test]
fn an_open_line_comment_reports_what_it_takes() -> Checked {
    let pair = [
        (STRUCTURE, "/children/0/children/0"),
        (FIELD, "/children/0/children/0/children/1/value"),
        (STRUCTURE, "/children/0/children/1"),
    ];
    written(
        &json!([paragraph(&[
            node("strong", &[text("q"), comment("hi")]),
            code("x")
        ])]),
        "{*q %% hi*}`x`\n",
        &pair,
    )?;
    let link = json!({"type": "link", "href": "u", "children": [text("q"), comment("hi")]});
    written(
        &json!([paragraph(&[link, code("x")])]),
        "[q %% hi](u)`x`\n",
        &pair,
    )?;
    written(
        &json!([paragraph(&[text("a"), comment("x"), hard(), text("b")])]),
        "a %% x\\\nb\n",
        &[
            (FIELD, "/children/0/children/1/value"),
            (STRUCTURE, "/children/0/children/2"),
        ],
    )?;
    // The comment ends at its own line, so nothing behind that line is taken.
    written(
        &json!([paragraph(&[
            node("strong", &[text("q"), comment("hi"), soft(), text("z")]),
            code("x")
        ])]),
        "*q %% hi\nz*`x`\n",
        &[],
    )?;
    written(
        &json!([paragraph(&[node("strong", &[comment("hi")])])]),
        "{* %% hi*}\n",
        &[
            (STRUCTURE, "/children/0/children/0"),
            (FIELD, "/children/0/children/0/children/0/value"),
        ],
    )
}

/// carve#8644: the line feed behind a text that ends in CR is part of that CRLF, so the soft break is gone.
#[test]
fn a_soft_break_behind_a_carriage_return_is_reported() -> Checked {
    let cr = (FIELD, "/children/0/children/0/value");
    written(
        &json!([paragraph(&[text("a\r"), soft()])]),
        "a\r\n",
        &[cr, (STRUCTURE, "/children/0/children/1")],
    )?;
    written(
        &json!([paragraph(&[text("a\r"), soft(), soft()])]),
        "a\r\n",
        &[
            cr,
            (STRUCTURE, "/children/0/children/1"),
            (STRUCTURE, "/children/0/children/2"),
        ],
    )
}

/// carve#8641: a blank that ends the written line is dropped, whatever stands unwritten behind it.
#[test]
fn a_blank_behind_which_nothing_is_written_is_dropped() -> Checked {
    let caps = |children: &[Value]| node("small_caps", children);
    let lost = [(STRUCTURE, "/children/0/children/1")];
    for (behind, source) in [
        (vec![caps(&[soft()]), text("z")], "b\nz\n"),
        (vec![caps(&[])], "b\n"),
        (vec![caps(&[]), text("")], "b\n"),
        (vec![caps(&[text(" ")])], "b\n"),
        (vec![node("strong", &[])], "b\n"),
        (
            vec![json!({"type": "citation_group", "raw": "", "children": []})],
            "b\n",
        ),
        (vec![caps(&[text("c")]), soft(), text("z")], "b c\nz\n"),
        (
            vec![json!({"type": "ruby", "pairs": []}), soft(), text("z")],
            "b\nz\n",
        ),
        (
            vec![
                json!({"type": "inline_extension", "name": "x.w", "version": "1.0", "children": [], "fallback": []}),
                soft(),
                text("z"),
            ],
            "b\nz\n",
        ),
    ] {
        let is_extension = behind[0]["type"] == "inline_extension";
        let mut children = vec![text("b ")];
        children.extend(behind);
        // C2-W-167: the declaration of the extension is lost with its node.
        let declared = is_extension.then_some((FIELD, "/extensions"));
        let lost: Vec<_> = declared.into_iter().chain(lost).collect();
        written(&json!([paragraph(&children)]), source, &lost)?;
    }
    written(
        &json!([paragraph(&[caps(&[text("b ")]), soft(), text("z")])]),
        "b\nz\n",
        &[(STRUCTURE, "/children/0/children/0")],
    )?;
    written(
        &json!([{"type": "heading", "level": 1, "children": [text("b "), caps(&[])]}]),
        "= b\n",
        &lost,
    )
}

/// carve#8612: the text of an unwritten wrapper takes the escapes it needs in its place.
#[test]
fn the_text_of_an_unwritten_wrapper_is_escaped_in_its_place() -> Checked {
    let caps = |value: &str| node("small_caps", &[text(value)]);
    for (children, source, at) in [
        (vec![caps("*b*")], "\\*b*\n", 0),
        (vec![text("a "), caps(":wiki[x]")], "a \\:wiki[x]\n", 1),
        (
            vec![text("q#"), caps(":wiki[x]"), text("z")],
            "q#\\:wiki[x]z\n",
            1,
        ),
    ] {
        let path = format!("/children/0/children/{at}");
        written(
            &json!([paragraph(&children)]),
            source,
            &[(STRUCTURE, &path)],
        )?;
    }
    Ok(())
}

/// carve#8645: only a source form that reads back in its place stands, whatever else the document holds.
#[test]
fn a_source_that_does_not_open_in_its_place_gives_its_fallback() -> Checked {
    let source = |body: &str, fallback: &str| {
        json!({
            "type": "inline_extension", "name": "x.w", "version": "1.0", "children": [],
            "source": {"form": "inline", "name": "wiki", "body": body},
            "fallback": [text(fallback)],
        })
    };
    let wiki = json!({"type": "inline_extension", "name": "wiki", "children": [text("`a")]});
    let first = [(STRUCTURE, "/children/0/children/0")];
    written(
        &json!([
            paragraph(&[source("`a", "f"), code("c")]),
            paragraph(&[wiki])
        ]),
        "f`c`\n\n:wiki[`a]\n",
        &[(FIELD, "/extensions"), first[0]],
    )?;
    written(
        &json!([
            paragraph(&[source("`a", "!"), source("d", "f"), code("c")]),
            paragraph(&[source("`a", "!")]),
        ]),
        "!:wiki[d]`c`\n\n:wiki[`a]\n",
        &first,
    )?;
    let mut lines = Vec::new();
    for i in 0..9 {
        if i > 0 {
            lines.push(soft());
        }
        lines.extend([source("`a", "f"), code("c")]);
    }
    let long = "word ".repeat(840) + "end";
    let paths: Vec<_> = (0..9)
        .map(|i| format!("/children/0/children/{}", 3 * i))
        .collect();
    let lost = paths.iter().map(|path| (STRUCTURE, path.as_str()));
    let declared = [(FIELD, "/extensions")];
    let losses: Vec<_> = declared.into_iter().chain(lost).collect();
    written(
        &json!([paragraph(&lines), paragraph(&[text(&long)])]),
        &format!("{}\n\n{long}\n", ["f`c`"; 9].join("\n")),
        &losses,
    )
}

/// carve#8649: a line of a line block that holds a line comment alone writes as an empty line and keeps the block.
#[test]
fn a_comment_alone_on_a_line_of_a_line_block_is_reported() -> Checked {
    let line = |children: &[Value]| node("line", children);
    for value in ["hi", "hi\nz"] {
        let block = node(
            "line_block",
            &[
                line(&[text("a")]),
                line(&[comment(value)]),
                line(&[text("b")]),
            ],
        );
        written(
            &json!([block]),
            "::: |\na\n\nb\n:::\n",
            &[(STRUCTURE, "/children/0/children/1/children/0")],
        )?;
        written(
            &json!([node("line_block", &[line(&[comment(value)])])]),
            "::: |\n\n:::\n",
            &[(STRUCTURE, "/children/0/children/0/children/0")],
        )?;
        let list = json!([{
            "type": "list",
            "marker": {"char": "-", "kind": "bullet"},
            "spacing": "tight",
            "children": [{"type": "list_item", "children": [block]}],
        }]);
        written(
            &list,
            "- ::: |\n  a\n\n  b\n  :::\n",
            &[(
                STRUCTURE,
                "/children/0/children/0/children/0/children/1/children/0",
            )],
        )?;
    }
    Ok(())
}

/// carve#8655: a hard break at the end of a snippet keeps its backslash; one in front of more content has no form.
#[test]
fn a_snippet_keeps_the_hard_break_at_its_end() -> Checked {
    for (source, expected) in [
        ("{$v}: a\\\n", "{$v}: a\\\n"),
        ("{$v}: \\ \n", "{$v}: \\\n"),
        ("{$v}: a\\\nb\n", "{$v}: a\\\n\nb\n"),
        ("{$v .k}: a\\\\\\\n", "{$v .k}: a\\\\\\\n"),
    ] {
        formatted(source, expected)?;
    }
    let snippet = |children: &[Value]| json!([{"type": "snippet_definition", "name": "v", "children": children}]);
    written(&snippet(&[text("a"), hard()]), "{$v}: a\\\n", &[])?;
    written(&snippet(&[hard()]), "{$v}: \\\n", &[])?;
    written(
        &snippet(&[text("a"), hard(), text("b")]),
        "{$v}: a b\n",
        &[(STRUCTURE, "/children/0/children/1")],
    )
}

/// carve#8637: the first comment open at the end of a pair takes the rest, a second one included.
#[test]
fn the_first_open_comment_of_a_pair_takes_the_rest() -> Checked {
    let strong = node("strong", &[comment("1"), code("x"), comment("2")]);
    written(
        &json!([paragraph(&[strong])]),
        "{* %% 1`x` %% 2*}\n",
        &[
            (STRUCTURE, "/children/0/children/0"),
            (FIELD, "/children/0/children/0/children/0/value"),
            (STRUCTURE, "/children/0/children/0/children/1"),
            (STRUCTURE, "/children/0/children/0/children/2"),
        ],
    )
}

/// carve#8637: an escaped percent sign opens no comment with the raw text behind it, so the code is not lost.
#[test]
fn an_escaped_percent_sign_takes_nothing() -> Checked {
    let raw = json!({"type": "citation_group", "raw": "% hi", "children": []});
    written(
        &json!([paragraph(&[text("q %"), raw, code("x")])]),
        "q \\%% hi`x`\n",
        &[(STRUCTURE, "/children/0/children/1")],
    )
}

/// carve#8644: a citation group without raw text writes nothing between the carriage return and the soft break.
#[test]
fn an_empty_citation_group_stands_in_no_line_ending() -> Checked {
    let raw = json!({"type": "citation_group", "raw": "", "children": []});
    written(
        &json!([paragraph(&[text("a\r"), raw, soft()])]),
        "a\r\n",
        &[
            (FIELD, "/children/0/children/0/value"),
            (STRUCTURE, "/children/0/children/1"),
            (STRUCTURE, "/children/0/children/2"),
        ],
    )
}
