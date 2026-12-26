//! C2-W-088, C2-W-117 (carve-rs#6352): the blanks that start a line or a row of a cell are lost and reported, and what
//! stands behind them still reads back.
use crate::tree_losses::{FIELD, NODE, block, check, extension, row, soft, text};
use carve::api::{
    Carve, Error, ParseOptions, TreeReadOptions, WriteOptions, decode_tree, encode_tree,
    parse_with_layout,
};
use serde_json::{Value, json};

const ESCAPED: &str = "[\\^\\{t\\=\\\"\\^\\[\\\"\\}\\^\\[a\\]]{.c}";

/// A span that reads back only with all of its punctuation escaped.
fn span() -> Value {
    json!({"type": "span", "attrs": {"classes": ["c"]}, "children": [text("^{t=\"^[\"}^[a]")]})
}

fn paragraph(content: &Value) -> Value {
    block("paragraph", content)
}

fn list(term: &Value, description: &Value) -> Value {
    let description = block("definition_description", &json!([paragraph(description)]));
    block(
        "definition_list",
        &json!([block("definition_term", term), description]),
    )
}

/// Each block that holds lines, with `content` in it, the source around that content and the path of its nodes.
fn hosts(content: &Value) -> Vec<(Value, &'static str, &'static str, &'static str)> {
    let a = json!([text("a")]);
    let item = block("list_item", &json!([paragraph(content)]));
    let marker = json!({"kind": "bullet", "char": "-"});
    vec![
        (paragraph(content), "", "\n", "/0"),
        (
            json!({"type": "heading", "level": 1, "children": content}),
            "= ",
            "\n",
            "/0",
        ),
        (list(content, &a), ":: ", "\n: a\n", "/0/0"),
        (list(&a, content), ":: a\n: ", "\n", "/0/1/0"),
        (
            json!({"type": "list", "marker": marker, "spacing": "tight", "children": [item]}),
            "- ",
            "\n",
            "/0/0/0",
        ),
        (
            block("block_quote", &json!([paragraph(content)])),
            "> ",
            "\n",
            "/0/0",
        ),
    ]
}

#[test]
fn a_span_behind_a_blank_of_a_cell_reads_back() -> Result<(), Error> {
    let cell = "/0/0/0/0/0";
    for (content, blank) in [
        (json!([text(" x"), span()]), "/0/value"),
        (json!([text("\tx"), span()]), "/0/value"),
        (json!([text(" "), text("x"), span()]), "/0/value"),
    ] {
        let source = format!("| x{ESCAPED} |\n");
        check(
            &[row(&[content])],
            &source,
            &[(FIELD, &format!("{cell}{blank}"))],
        )?;
    }
    let caps = block("small_caps", &json!([text(" ")]));
    for (node, blank) in [
        (
            extension(&json!([]), &json!([text(" ")])),
            "/0/fallback/0/value",
        ),
        (caps, "/0/0/value"),
    ] {
        let content = json!([node, text("x"), span()]);
        let lost = [
            (NODE, format!("{cell}/0")),
            (FIELD, format!("{cell}{blank}")),
        ];
        let lost: Vec<_> = lost
            .iter()
            .map(|(code, path)| (*code, path.as_str()))
            .collect();
        check(&[row(&[content])], &format!("| x{ESCAPED} |\n"), &lost)?;
    }
    Ok(())
}

#[test]
fn a_span_behind_a_blank_at_the_start_of_a_block_reads_back() -> Result<(), Error> {
    for blank in [" ", "\t"] {
        for (block, before, behind, path) in hosts(&json!([text(blank), text("x"), span()])) {
            let source = format!("{before}{blank}x{ESCAPED}{behind}");
            check(&[block], &source, &[(FIELD, &format!("{path}/0/value"))])?;
        }
        let fallback = extension(&json!([]), &json!([text(blank)]));
        for (block, before, behind, path) in hosts(&json!([fallback, span()])) {
            let source = format!("{before}{blank}{ESCAPED}{behind}");
            let lost = [
                (NODE, format!("{path}/0")),
                (FIELD, format!("{path}/0/fallback/0/value")),
            ];
            let lost: Vec<_> = lost
                .iter()
                .map(|(code, path)| (*code, path.as_str()))
                .collect();
            check(&[block], &source, &lost)?;
        }
    }
    Ok(())
}

#[test]
fn a_span_behind_a_blank_of_a_later_line_reads_back() -> Result<(), Error> {
    let content = json!([text("y"), soft(), text(" x"), span()]);
    check(
        &[paragraph(&content)],
        &format!("y\n x{ESCAPED}\n"),
        &[(FIELD, "/0/2/value")],
    )
}

/// C2-W-124: the soft break is the one loss, in a cell and in a line of a line block.
#[test]
fn a_span_behind_a_lost_soft_break_reads_back() -> Result<(), Error> {
    let content = json!([text("y"), soft(), text("x"), span()]);
    let lost = [(NODE, "/0/0/0/0/0/1")];
    check(
        &[row(std::slice::from_ref(&content))],
        &format!("| y x{ESCAPED} |\n"),
        &lost,
    )?;
    let line = block("line_block", &json!([block("line", &content)]));
    check(
        &[line],
        &format!("::: |\ny\nx{ESCAPED}\n:::\n"),
        &[(NODE, "/0/0/1")],
    )
}

/// C2-W-124: a node that reads back has no report beside the losses in it.
#[test]
fn a_loss_in_a_line_or_heading_leaves_the_node_alone() -> Result<(), Error> {
    let content = json!([text("a"), {"type": "hard_break"}, text("b")]);
    let line = block("line_block", &json!([block("line", &content)]));
    check(&[line], "::: |\na\nb\n:::\n", &[(NODE, "/0/0/1")])?;
    let heading =
        json!({"type": "heading", "level": 1, "children": [text(" ^{t=\"^[\"}^[a]"), soft()]});
    check(
        &[heading],
        "=  ^{t=\"^[\"}^\\[a]\n",
        &[(FIELD, "/0/0/value"), (NODE, "/0/1")],
    )
}

/// The blank and the field of one text are two losses.
#[test]
fn a_text_with_a_direction_reports_its_blank_too() -> Result<(), Error> {
    let directed = json!({"type": "text", "value": " x", "lang": "de"});
    let content = json!([text("y"), soft(), directed, span()]);
    check(
        &[paragraph(&content)],
        &format!("y\n x{ESCAPED}\n"),
        &[(FIELD, "/0/2/lang"), (FIELD, "/0/2/value")],
    )
}

/// The authored blocks of a layout take the losses of the candidate before them back, but not those of every spelling.
#[test]
fn a_layout_hides_no_blank_of_a_cell() -> Result<(), Error> {
    for (content, lost) in [
        (json!([text("a"), soft(), text("b")]), "/1"),
        (json!([text(" a"), span()]), "/0/value"),
    ] {
        let parsed = parse_with_layout("| a | *b* |\n\nx *y* z\n", &ParseOptions::default())?;
        let mut tree: Value = serde_json::from_str(&encode_tree(&parsed.tree)).unwrap_or_default();
        let cell = "/children/0/children/0/children/0/children/0/children/0/children";
        if let Some(children) = tree.pointer_mut(cell) {
            *children = content;
        }
        let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
        let mut options = WriteOptions::default();
        options.layout = Some(parsed.layout);
        let written = Carve::new().write_with_diagnostics(&tree, &options)?;
        let paths: Vec<_> = (written.diagnostics.iter())
            .filter_map(|d| d.path.clone())
            .collect();
        assert_eq!(paths, [format!("{cell}{lost}")], "{}", written.source);
    }
    Ok(())
}

/// carve#8805: a text of blanks alone changes no escape behind it. carve#6451: a text that loses only its first blanks
/// did not read back, so the group takes the escapes of the openers alone.
#[test]
fn a_blank_text_keeps_the_escapes_behind_it() -> Result<(), Error> {
    let strong = block("strong", &json!([text("b")]));
    let hard = json!({"type": "hard_break"});
    for (line_break, end) in [(soft(), ""), (hard, "\\")] {
        for (start, line) in [
            (" ", " *b* \\`c\\`"),
            ("\t", "\t*b* \\`c\\`"),
            (" x ", " x *b* \\`c`"),
        ] {
            let content = json!([text("a"), line_break, text(start), strong, text(" `c`")]);
            check(
                &[paragraph(&content)],
                &format!("a{end}\n{line}\n"),
                &[(FIELD, "/0/2/value")],
            )?;
        }
    }
    Ok(())
}

/// C2-W-088: the openers alone are no spelling where a closer left open takes in the nodes behind it.
#[test]
fn a_backtick_behind_a_lost_blank_takes_no_sibling_in() -> Result<(), Error> {
    let strong = block("strong", &json!([text("b")]));
    let hard = json!({"type": "hard_break"});
    let space = json!({"type": "non_breaking_space"});
    for (sibling, after, source) in [
        (strong, " `y`", " \\`x\\`*b* \\`y`\n"),
        (space, "`y`", " \\`x\\`\\ \\`y`\n"),
        (hard, "`y`", " \\`x\\`\\\n\\`y`\n"),
    ] {
        let content = json!([text(" `x`"), sibling, text(after)]);
        check(&[paragraph(&content)], source, &[(FIELD, "/0/0/value")])?;
        let heading = json!({"type": "heading", "level": 1, "children": content});
        let lines = source.trim_end().replace('\n', "\n  ");
        check(
            &[heading],
            &format!("= {lines}\n"),
            &[(FIELD, "/0/0/value")],
        )?;
    }
    Ok(())
}

/// C2-W-117: an empty text behind a break is lost beside the blank, and a blank hides no loss of another paragraph.
#[test]
fn an_empty_text_behind_a_break_is_reported_beside_a_blank() -> Result<(), Error> {
    let hard = json!({"type": "hard_break"});
    let empty = paragraph(&json!([text("a"), hard, text("")]));
    let content = json!([text(" x"), hard, text("")]);
    check(
        &[paragraph(&content)],
        " x\\\n",
        &[(FIELD, "/0/0/value"), (NODE, "/0/2")],
    )?;
    let blank = paragraph(&json!([text(" x")]));
    check(
        &[block("block_quote", &json!([blank, empty]))],
        ">  x\n>\n> a\\\n",
        &[(FIELD, "/0/0/0/value"), (NODE, "/0/1/2")],
    )
}

/// C2-W-117: a hard break that splits a line of a line block is reported alone, without the line.
#[test]
fn a_break_that_splits_a_line_is_reported_once() -> Result<(), Error> {
    let strong = block("strong", &json!([text("b")]));
    let hard = json!({"type": "hard_break"});
    let line = block("line", &json!([text("a"), hard, strong]));
    let last = block("line", &json!([text("z")]));
    check(
        &[block("line_block", &json!([line, last]))],
        "::: |\na\n*b*\nz\n:::\n",
        &[(NODE, "/0/0/1")],
    )
}
