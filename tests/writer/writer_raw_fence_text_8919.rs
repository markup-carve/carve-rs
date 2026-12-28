//! C2-W-117: a raw block written as text takes in no block behind it, and an escape of a text leaves the nodes beside it.
use crate::tree_losses::{FIELD, NODE, block, check, comment, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

const CODE: &str = "```\na\n```\n";
const RAW: &str = "\\```==1\na\n\\```\n";

fn raw(format: &str, value: &str) -> Value {
    json!({"type": "raw_block", "format": format, "value": value})
}

fn code(value: &str) -> Value {
    json!({"type": "code_block", "value": value})
}

fn paragraph(value: &str) -> Value {
    block("paragraph", &json!([text(value)]))
}

fn item(blocks: &Value) -> Value {
    json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
        "children": [block("list_item", blocks)]})
}

fn html(format: &str, value: &str) -> Result<String, Error> {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [raw(format, value)]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let rendered = carve::api::render(&written.source, &carve::api::RenderOptions::default())?;
    Ok(rendered.trim().to_string())
}

#[test]
fn the_blocks_behind_a_raw_block_written_as_text_read_back() -> Result<(), Error> {
    let lost = [(NODE, "/0")];
    let blocks = [raw("=1", "a\n"), paragraph("b"), code("a\n")];
    check(&blocks, &format!("{RAW}\nb\n\n{CODE}"), &lost)?;
    // C2-W-033: a value without a final line feed has a report of its own.
    check(
        &[raw("=1", "a\n"), paragraph("b"), code("a")],
        &format!("{RAW}\nb\n\n{CODE}"),
        &[(NODE, "/0"), (FIELD, "/2/value")],
    )?;
    check(
        &[
            code("a\n"),
            raw("=1", "a\n"),
            paragraph("b"),
            raw("1", ""),
            code("a\n"),
        ],
        &format!("{CODE}\n{RAW}\nb\n\n\\```=1\n\\```\n\n{CODE}"),
        &[(NODE, "/1"), (NODE, "/3")],
    )?;
    for format in ["", "1\nb", "a`"] {
        let lines = format!("\\```={}\na\n\\```\n", format.replace('`', "\\`"));
        check(
            &[raw(format, "a\n"), code("a\n")],
            &format!("{lines}\n{CODE}"),
            &lost,
        )?;
    }
    check(
        &[raw("html", "a\n"), code("a\n")],
        &format!("```=html\na\n```\n\n{CODE}"),
        &[],
    )
}

#[test]
fn they_do_in_a_container() -> Result<(), Error> {
    let blocks = json!([raw("=1", "a\n"), paragraph("b"), code("a\n")]);
    check(
        &[block("block_quote", &blocks)],
        "> \\```==1\n> a\n> \\```\n>\n> b\n>\n> ```\n> a\n> ```\n",
        &[(NODE, "/0/0")],
    )?;
    check(
        &[item(&blocks)],
        "- \\```==1\n  a\n  \\```\n\n  b\n\n  ```\n  a\n  ```\n",
        &[(NODE, "/0/0/0")],
    )
}

#[test]
fn a_comment_line_behind_it_stays_apart() -> Result<(), Error> {
    let line = comment("line", "z");
    check(
        &[raw("=1", "a\n"), line.clone(), code("a\n")],
        &format!("{RAW}\n%% z\n\n{CODE}"),
        &[(NODE, "/0")],
    )?;
    check(
        &[block("block_quote", &json!([raw("=1", "a\n"), line]))],
        "> \\```==1\n> a\n> \\```\n>\n> %% z\n",
        &[(NODE, "/0/0")],
    )
}

#[test]
fn the_openers_in_its_value_are_text() -> Result<(), Error> {
    let lost = [(NODE, "/0")];
    for (value, lines) in [
        (
            "```js\nx\n%%%\n  :::\n",
            "\\```==1\n\\```js\nx\n\\%%%\n  \\:::\n\\```\n",
        ),
        (
            "```\n%% c\n",
            "\\`\\`\\`\\`==1\n\\```\n\\%% c\n\\`\\`\\`\\`\n",
        ),
        (
            "\n> q\n\n1. i\n\n[^n]: x\n\n# h\n\np\n",
            "\\```==1\n\n\\> q\n\n1\\. i\n\n\\[^n]: x\n\n\\# h\n\np\n\\```\n",
        ),
        ("\n---foo\n", "\\```==1\n\n\\---foo\n\\```\n"),
        ("***\n| a |\n", "\\```==1\n\\***\n\\| a |\n\\```\n"),
    ] {
        let blocks = [raw("=1", value), paragraph("b"), code("a\n")];
        check(&blocks, &format!("{lines}\nb\n\n{CODE}"), &lost)?;
    }
    for (value, shown) in [
        ("```\n", "````=1\n```\n````"),
        ("x `` y\n", "```=1\nx `` y\n```"),
        ("x ``` y\n", "```=1\nx ``` y\n```"),
        ("\\` z `\n", "```=1\n` z `\n```"),
        (
            "```js\n%% gone\nx %% gone\n",
            "```=1\n```js\n%% gone\nx %% gone\n```",
        ),
        ("a {% b %} c\n", "```=1\na {% b %} c\n```"),
        ("```\nx\u{a0}%% kept\n", "````=1\n```\nx&nbsp;%% kept\n````"),
    ] {
        assert_eq!(html("1", value)?, format!("<p>{shown}</p>"));
    }
    Ok(())
}

#[test]
fn a_raw_block_that_reads_back_with_its_first_word_stays_one() -> Result<(), Error> {
    let note = json!({"type": "footnote", "key": "q", "namespace": "footnote",
        "children": [raw("a b", "x\n"), paragraph("b")]});
    check(
        &[paragraph("n"), note],
        "n\n\n[^q]: ```=a b\n  x\n  ```\n\n  b\n",
        &[(FIELD, "/1/0/format")],
    )?;
    let blocks = json!([raw("a\n```", "x\n"), paragraph("b")]);
    check(
        &[block("block_quote", &blocks)],
        "> ````=a\n> ```\n> x\n> ````\n>\n> b\n",
        &[(FIELD, "/0/0/format"), (FIELD, "/0/0/value")],
    )
}

/// A text of brackets that nest deeper than one parse reads, and how it is written.
fn nested(depth: usize) -> (Value, String) {
    let targets = "](u)".repeat(depth);
    let opened = |opener: &str| format!("{}z{targets}", opener.repeat(depth));
    (text(&opened("![")), opened("!\\["))
}

/// The code span `b` joins the one in front of it, which starts the repair of the text.
#[test]
fn the_nodes_beside_a_text_of_nested_brackets_stay() -> Result<(), Error> {
    let span = |value: &str| json!({"type": "code", "value": value});
    let link = json!({"type": "link", "href": "legit", "children": [text("OK")]});
    let image = json!({"type": "image", "src": "pic", "alt": "i"});
    let mark = json!({"type": "footnote_ref", "key": "q", "namespace": "footnote"});
    let auto = json!({"type": "autolink", "href": "https://e.x"});
    let strong = json!({"type": "strong", "children": [text("s")], "attrs": {"classes": ["c"]}});
    let (four, four_text) = nested(4);
    let (three, three_text) = nested(3);
    let (seven, seven_text) = nested(7);
    let (a, b) = (span("a"), span("b"));
    for (nodes, source, lost) in [
        (
            json!([link, text(" "), a, b, four]),
            format!("[OK](legit) `ab`{four_text}\n"),
            3,
        ),
        (
            json!([a, b, three, image, three]),
            format!("`ab`{three_text}![i](pic){three_text}\n"),
            1,
        ),
        (
            json!([mark, auto, a, b, seven]),
            format!("[^q]<https://e.x>`ab`{seven_text}\n"),
            3,
        ),
        (
            json!([strong, a, b, four]),
            format!("*s*{{.c}}`ab`{four_text}\n"),
            2,
        ),
    ] {
        let path = format!("/0/{lost}");
        check(&[block("paragraph", &nodes)], &source, &[(NODE, &path)])?;
    }
    Ok(())
}

fn definition(key: &str, href: &str) -> Value {
    json!({"type": "link_reference_definition", "namespace": "link", "key": key, "href": href})
}

fn reference(value: &str, href: &str) -> Value {
    json!({"type": "link", "key": "r", "refForm": "full", "namespace": "link", "href": href,
        "children": [text(value)]})
}

#[test]
fn a_reference_beside_a_raw_block_with_its_target_stays() -> Result<(), Error> {
    let ok = block("paragraph", &json!([reference("OK", "x(y)")]));
    let raw = raw("1", "[z](x(y))\n");
    let lines = "\\```=1\n\\[z](x(y))\n\\```\n";
    check(
        &[raw.clone(), ok.clone(), definition("r", "x(y)")],
        &format!("{lines}\n[OK][r]\n\n[r]: x(y)\n"),
        &[(NODE, "/0")],
    )?;
    check(
        &[ok, raw, definition("r", "x(y)")],
        &format!("[OK][r]\n\n{lines}\n[r]: x(y)\n"),
        &[(NODE, "/1")],
    )
}

/// The source of a paragraph with `nodes` and a definition of `r`.
fn beside_definition(nodes: &Value) -> Result<String, Error> {
    let blocks = [block("paragraph", nodes), definition("r", "ref")];
    let tree = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    Ok(written.source)
}

#[test]
fn a_text_gives_no_reference_where_another_link_is_lost() -> Result<(), Error> {
    let span = |value: &str| json!({"type": "code", "value": value});
    let lost = json!({"type": "link", "href": "u v", "children": [text("l")]});
    let (a, b) = (span("a"), span("b"));
    let images = format!("{}x{}", "![".repeat(4), "][r]".repeat(4));
    for nodes in [
        json!([lost, a, b, text("[z][r]"), nested(6).0]),
        json!([lost, a, b, text("[[[z][r]][r]")]),
        json!([a, b, text(&images)]),
    ] {
        let source = beside_definition(&nodes)?;
        let shown = carve::api::render(&source, &carve::api::RenderOptions::default())?;
        assert!(!shown.contains("\"ref\""), "{source}");
    }
    Ok(())
}

#[test]
fn a_link_or_a_note_that_holds_brackets_stays_whole() -> Result<(), Error> {
    let span = |value: &str| json!({"type": "code", "value": value});
    let note = block("inline_footnote", &json!([text("note [x] ok")]));
    let (four, four_text) = nested(4);
    check(
        &[block(
            "paragraph",
            &json!([note, span("a"), span("b"), four]),
        )],
        &format!("^[note \\[x\\] ok]`ab`{four_text}\n"),
        &[(NODE, "/0/2")],
    )
}

/// Blank lines split the raw block into paragraphs, and what stands behind it is still compared with its own block.
#[test]
fn the_blocks_behind_a_split_raw_block_are_not_reported() -> Result<(), Error> {
    let lines = "\\```==1\n\n\\- i\n\n\n\\```\n";
    let heading = json!({"type": "heading", "level": 2, "children": [text("h")]});
    let blocks = [raw("=1", "\n- i\n\n\n"), heading, code("a\n")];
    let lost = [(NODE, "/0")];
    check(&blocks, &format!("{lines}\n== h\n\n{CODE}"), &lost)?;
    let quoted = json!([
        raw("=1", "\n\n\n"),
        json!({"type": "thematic_break"}),
        paragraph("b")
    ]);
    check(
        &[block("block_quote", &quoted)],
        "> \\```==1\n>\n>\n>\n> \\```\n>\n> ***\n>\n> b\n",
        &[(NODE, "/0/0")],
    )
}

/// The writer knows which text is raw, so an equal link of the tree beside it stays.
#[test]
fn a_link_in_its_value_is_text_beside_an_equal_link() -> Result<(), Error> {
    let link = |value: &str, key: &str| {
        let link = json!({"type": "link", "key": key, "refForm": "full", "namespace": "link", "href": "x",
            "children": [text(value)]});
        block("paragraph", &json!([link]))
    };
    let lost = [(NODE, "/0")];
    for (label, key, value) in [
        ("R", "r", "Download"),
        ("a b", "ab", "Download"),
        ("r", "r", "Download now"),
        ("r", "r", "Download"),
    ] {
        let mut blocks = vec![
            raw("1", &format!("[Download][{label}]\n")),
            link(value, key),
            definition(key, "x"),
        ];
        let mut lines =
            format!("\\```=1\n\\[Download]\\[{label}]\n\\```\n\n[{value}][{key}]\n\n[{key}]: x\n");
        if label != key {
            blocks.push(definition(label, "y"));
            lines = format!("{lines}\n[{label}]: y\n");
        }
        check(&blocks, &lines, &lost)?;
    }
    check(
        &[raw("1", "[r] [0]\n"), definition("r", "x")],
        "\\```=1\n\\[r] [0]\n\\```\n\n[r]: x\n",
        &lost,
    )
}

#[test]
fn a_note_or_a_heading_reference_in_its_value_is_text() -> Result<(), Error> {
    let note = json!({"type": "footnote", "key": "q", "namespace": "footnote",
        "children": [paragraph("n")]});
    check(
        &[raw("1", "```\n[^q]\n"), note],
        "\\`\\`\\`\\`=1\n\\```\n\\[^q]\n\\`\\`\\`\\`\n\n[^q]: n\n",
        &[(NODE, "/0")],
    )?;
    let heading = json!({"type": "heading", "level": 1, "children": [text("Title")]});
    check(
        &[heading, raw("1", "[z][Title]")],
        "= Title\n\n\\```=1\n\\[z][Title]\n\\```\n",
        &[(NODE, "/1")],
    )
}

#[test]
fn crlf_lines_in_its_value_split_it_too() -> Result<(), Error> {
    let blocks = json!([raw("1", "\r\n"), paragraph("b"), code("a\n")]);
    check(
        &[block("block_quote", &blocks)],
        "> \\```=1\n> \r\n> \\```\n>\n> b\n>\n> ```\n> a\n> ```\n",
        &[(NODE, "/0/0")],
    )
}

/// The report at the raw block excuses nothing behind it.
#[test]
fn a_link_behind_a_raw_block_keeps_the_escapes_of_its_text() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "u", "children": [text("`y`{=html}")]});
    let html = json!({"type": "raw_inline", "format": "html", "value": "<b>"});
    check(
        &[raw("=1", "a"), block("paragraph", &json!([link, html]))],
        "\\```==1\na\n\\```\n\n[\\`y\\`{=html}](u)`<b>`{=html}\n",
        &[(NODE, "/0")],
    )
}

/// Another loss in the same container ends the comparison in front of the raw inline.
#[test]
fn a_raw_inline_without_a_marker_is_reported_beside_another_loss() -> Result<(), Error> {
    let raw_inline = json!({"type": "raw_inline", "format": "=1", "value": "<b>"});
    let line = block(
        "paragraph",
        &json!([raw_inline, {"type": "code", "value": "a"}]),
    );
    let alone = block("paragraph", &json!([raw_inline]));
    let quote = |blocks: &Value| block("block_quote", blocks);
    let span = "> `<b>`{==1}`a`\n";
    let fence = "> \\```==1\n> a\n> \\```\n";
    check(
        &[quote(&json!([line, raw("=1", "a\n")]))],
        &format!("{span}>\n{fence}"),
        &[(NODE, "/0/0/0"), (NODE, "/0/1")],
    )?;
    check(
        &[quote(&json!([raw("=1", "a\n"), line]))],
        &format!("{fence}>\n{span}"),
        &[(NODE, "/0/0"), (NODE, "/0/1/0")],
    )?;
    check(
        &[quote(&json!([line, code("a")]))],
        &format!("{span}>\n> ```\n> a\n> ```\n"),
        &[(NODE, "/0/0/0"), (FIELD, "/0/1/value")],
    )?;
    check(
        &[quote(&json!([alone, raw("=1", "a\n")]))],
        &format!("> `<b>`{{==1}}\n>\n{fence}"),
        &[(NODE, "/0/0/0"), (NODE, "/0/1")],
    )
}

/// C2-W-124: below a lost node only that one is reported, also where a later loss is what loses it.
#[test]
fn a_raw_inline_in_a_lost_mark_has_no_report_of_its_own() -> Result<(), Error> {
    let raw_inline = json!({"type": "raw_inline", "format": "=1", "value": "<b>"});
    let strong = block("strong", &json!([raw_inline, comment("line", "c")]));
    check(
        &[block("paragraph", &json!([raw_inline, strong]))],
        "`<b>`{==1}{*`<b>`{==1} %% c*}\n",
        &[(NODE, "/0/0"), (NODE, "/0/1"), (FIELD, "/0/1/1/value")],
    )
}
