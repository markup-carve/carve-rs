//! C2-W-002, C2-W-117: a loss that no spelling avoids is reported, and the texts beside it still take their escapes.
use crate::tree_losses::{FIELD, NODE, block, check, soft, text};
use carve::api::{
    Carve, Error, ParseOptions, TreeReadOptions, WriteOptions, decode_tree, parse_with_layout,
};
use serde_json::{Value, json};

const ARROW: &str = "\\<\\=\\=\\=\\>";

fn paragraph(value: &str) -> Value {
    block("paragraph", &json!([text(value)]))
}

fn quote(blocks: &Value) -> Value {
    block("block_quote", blocks)
}

/// C2-W-016: a CR at the end of a block, in front of the text, behind it, and in every kind of block.
#[test]
fn a_text_beside_a_block_that_ends_in_a_cr_reads_back() -> Result<(), Error> {
    let (cr, arrow) = (paragraph("a\r"), paragraph("<===>"));
    let first = [(FIELD, "/0/0/0/value")];
    check(
        &[quote(&json!([cr, arrow]))],
        &format!("> a\r\n>\n> {ARROW}\n"),
        &first,
    )?;
    check(
        &[quote(&json!([arrow, cr]))],
        &format!("> {ARROW}\n>\n> a\r\n"),
        &[(FIELD, "/0/1/0/value")],
    )?;
    check(
        &[quote(&json!([arrow, cr, paragraph("b")]))],
        &format!("> {ARROW}\n>\n> a\r\n>\n> b\n"),
        &[(FIELD, "/0/1/0/value")],
    )?;
    check(
        &[quote(&json!([quote(&json!([cr])), arrow]))],
        &format!("> > a\r\n>\n> {ARROW}\n"),
        &[(FIELD, "/0/0/0/0/value")],
    )?;
    let heading = json!({"type": "heading", "level": 2, "children": [text("a\r")]});
    check(
        &[block("div", &json!([heading, arrow]))],
        &format!(":::\n== a\r\n\n{ARROW}\n:::\n"),
        &first,
    )
}

/// The three trees that lost the report of the text when the content of a block with a lost field was compared again.
#[test]
fn a_text_and_a_cr_below_a_lost_field_read_back() -> Result<(), Error> {
    let line = block("paragraph", &json!([text("<===>"), text("y\r")]));
    let labeled = json!({"type": "div", "groupLabel": "a]b", "children": [line, paragraph("b")]});
    check(
        &[labeled],
        &format!(":::\n{ARROW}y\r\n\nb\n:::\n"),
        &[(FIELD, "/0/groupLabel"), (FIELD, "/0/0/1/value")],
    )?;
    let titled =
        json!({"type": "div", "title": [text("a\n")], "children": [line, paragraph("*b*")]});
    check(
        &[titled],
        &format!(":::\n{ARROW}y\r\n\n\\*b*\n:::\n"),
        &[
            (FIELD, "/0/title"),
            (FIELD, "/0/title/0/value"),
            (FIELD, "/0/0/1/value"),
        ],
    )
}

/// A loss of a node or of a list field, which the comparison finds in every candidate.
#[test]
fn a_text_beside_a_lost_node_or_field_reads_back() -> Result<(), Error> {
    let arrow = paragraph("<===>");
    let empty = block("paragraph", &json!([]));
    check(
        &[quote(&json!([empty, arrow]))],
        &format!("> {ARROW}\n"),
        &[(NODE, "/0/0")],
    )?;
    let item = |blocks: Value| block("list_item", &blocks);
    let loose = |blocks: Value| {
        json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "loose",
            "children": [item(blocks)]})
    };
    let spacing = [(FIELD, "/0/spacing")];
    check(&[loose(json!([arrow]))], &format!("- {ARROW}\n"), &spacing)?;
    // A block that reads back bare takes no escape.
    check(
        &[loose(json!([arrow, paragraph("a, (b).")]))],
        &format!("- {ARROW}\n\n  a, (b).\n"),
        &spacing,
    )?;
    let bare = [empty, arrow, paragraph("a, (b).")];
    check(
        &[quote(&json!(bare))],
        &format!("> {ARROW}\n>\n> a, (b).\n"),
        &[(NODE, "/0/0")],
    )
}

/// Two dashes lost to a longer one hide no arrow that the tree does not have.
#[test]
fn a_lost_sign_does_not_make_up_for_a_new_one() -> Result<(), Error> {
    let dash =
        json!({"type": "smart_punctuation", "kind": "en_dash", "glyph": "–", "source": "--"});
    let dashes = block("paragraph", &json!([dash, dash, dash]));
    let blocks = [quote(&json!([dashes, paragraph("<===>")]))];
    let written = write(&blocks, &WriteOptions::default())?;
    assert!(written.ends_with(&format!("> {ARROW}\n")), "{written}");
    Ok(())
}

/// With an authored source the step waits until that source has failed.
#[test]
fn a_layout_keeps_the_escapes_too() -> Result<(), Error> {
    let options = || -> Result<WriteOptions, Error> {
        let mut options = WriteOptions::default();
        options.layout = Some(parse_with_layout("", &ParseOptions::default())?.layout);
        Ok(options)
    };
    let empty = block("paragraph", &json!([]));
    let blocks = [quote(&json!([empty, paragraph("<===>")]))];
    assert_eq!(write(&blocks, &options()?)?, format!("> {ARROW}\n"));
    let blocks = [quote(&json!([paragraph("a\r"), paragraph("<===>")]))];
    assert_eq!(
        write(&blocks, &options()?)?,
        format!("> a\r\n>\n> {ARROW}\n")
    );
    Ok(())
}

fn write(blocks: &[Value], options: &WriteOptions) -> Result<String, Error> {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, options)?;
    Ok(written.source.to_string())
}

/// C2-W-016: the report names the text that holds the CR, not the one it is joined with.
#[test]
fn a_cr_in_a_text_of_its_own_is_the_only_one_reported() -> Result<(), Error> {
    let loose = |blocks: Value| {
        json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "loose",
            "children": [block("list_item", &blocks)]})
    };
    let losses = [(FIELD, "/0/spacing"), (FIELD, "/0/0/0/1/value")];
    let line = block("paragraph", &json!([text("a"), text("\r")]));
    check(
        &[loose(json!([line, paragraph("b")]))],
        "- a\r\n\n  b\n",
        &losses,
    )?;
    let lines = block(
        "paragraph",
        &json!([text("a"), text("\r"), soft(), text("c")]),
    );
    check(
        &[loose(json!([lines, paragraph("b")]))],
        "- a\r\n  c\n\n  b\n",
        &losses,
    )
}
