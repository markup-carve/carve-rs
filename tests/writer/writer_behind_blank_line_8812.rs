//! C2-W-088, C2-W-117: the text behind a node over a blank line stands in another block of the parse and keeps its
//! escapes. C2-W-124: only the node is reported.

use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

/// The source of a document of `children` and its losses, each path without its `children` steps.
fn write(children: &Value) -> (String, Vec<String>) {
    let tree = json!({ "type": "document", "astVersion": "3.0", "children": children });
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())
        .expect("a valid tree");
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("a write");
    let losses = written.diagnostics.iter().map(|entry| {
        let path = entry.path.as_deref().unwrap_or("");
        path.replace("/children", "")
    });
    (written.source, losses.collect())
}

fn raw() -> Value {
    json!({ "type": "raw_inline", "format": "html", "value": "a\n\nb" })
}

fn text(value: &str) -> Value {
    json!({ "type": "text", "value": value })
}

fn block(kind: &str, children: &Value) -> Value {
    json!({ "type": kind, "children": children })
}

#[test]
fn text_behind_a_node_over_a_blank_line_keeps_its_escapes() {
    let math = json!({ "type": "math", "display": false, "value": "a\n\nb" });
    let comment = json!({ "type": "comment", "form": "braced", "value": "a\n\nb" });
    for (node, start) in [
        (raw(), "`a\n\nb`{=html}"),
        (math, "$`a\n\nb`"),
        (comment, "{% a\n\nb %}"),
    ] {
        let children = json!([node, text(" *x* [c](d)")]);
        let (source, losses) = write(&json!([block("paragraph", &children)]));
        assert_eq!(source, format!("{start} \\*x* \\[c](d)\n"));
        assert_eq!(losses, ["/0/0"], "{source}");
    }
}

#[test]
fn it_keeps_them_in_each_part_of_the_line() {
    let link = json!({ "type": "link", "href": "u", "children": [raw(), text(" *x*")] });
    let strong = block("strong", &json!([raw()]));
    let soft = json!({ "type": "soft_break" });
    for (children, expected, lost) in [
        (
            json!([text("*x*"), raw(), text(" *y*")]),
            "\\*x*`a\n\nb`{=html} \\*y*\n",
            vec!["/0/1"],
        ),
        (
            json!([raw(), text(" *x* "), raw(), text(" *y*")]),
            "`a\n\nb`{=html} \\*x* `a\n\nb`{=html} \\*y*\n",
            vec!["/0/0", "/0/2"],
        ),
        (
            json!([raw(), text(" *x*"), soft, text("*y*")]),
            "`a\n\nb`{=html} \\*x*\n\\*y*\n",
            vec!["/0/0"],
        ),
        (
            json!([link, text(" /z/")]),
            "[`a\n\nb`{=html} \\*x*](u) \\/z/\n",
            vec!["/0/0"],
        ),
        (
            json!([strong, text(" /x/")]),
            "*`a\n\nb`{=html}* \\/x/\n",
            vec!["/0/0"],
        ),
    ] {
        let (source, losses) = write(&json!([block("paragraph", &children)]));
        assert_eq!(source, expected);
        assert_eq!(losses, lost, "{source}");
    }
    let inner = block("paragraph", &json!([raw(), text(" *x*")]));
    let (source, losses) = write(&json!([block("block_quote", &json!([inner]))]));
    assert_eq!(source, "> `a\n>\n> b`{=html} \\*x*\n");
    assert_eq!(losses, ["/0/0/0"]);
}

#[test]
fn only_such_nodes_are_reported_among_the_blocks_of_a_quote() {
    let paragraph = |children: Value| block("paragraph", &children);
    let comment = json!({ "type": "comment", "form": "braced", "value": "a\n\nb" });
    let image = json!({ "type": "image", "src": "a\nb", "alt": "x" });
    let quote = json!([
        paragraph(json!([raw(), text(" x")])),
        paragraph(json!([text("*v*")])),
        paragraph(json!([comment, text(" y")])),
        paragraph(json!([text("*w*")])),
        paragraph(json!([image])),
    ]);
    let (source, losses) = write(&json!([block("block_quote", &quote)]));
    let expected = "> `a\n>\n> b`{=html} x\n>\n> \\*v*\n>\n> {% a\n>\n> b %} y\n>\n> \\*w*\n>\n> ![x](a\n> b)\n";
    assert_eq!(source, expected);
    assert_eq!(losses, ["/0/0/0", "/0/2/0", "/0/4/0"]);
}

#[test]
fn a_cell_that_starts_with_a_blank_keeps_the_escapes_behind_it() {
    let cell = |children: Value| {
        json!({ "type": "table_cell", "header": false,
            "children": [block("cell_paragraph", &children)] })
    };
    let image = json!([{ "type": "image", "src": "i.png", "alt": "i" }]);
    for children in [json!([text(" b"), text(" *c*")]), json!([text(" b *c*")])] {
        let row = block("table_row", &json!([cell(children), cell(image.clone())]));
        let column = json!({ "type": "table_column" });
        let table = json!({ "type": "table", "columns": [column, column],
            "children": [block("table_body", &json!([row]))] });
        assert_eq!(write(&json!([table])).0, "|  b \\*c* | ![i](i.png) |\n");
    }
}

#[test]
fn a_mark_over_a_line_end_of_a_line_block_hides_no_other_loss() {
    let broken = block(
        "emphasis",
        &json!([text("a"), { "type": "soft_break" }, text("b")]),
    );
    let image = json!({ "type": "image", "src": "a\nb", "alt": "x" });
    let lines = json!([
        block("line", &json!([image])),
        block("line", &json!([broken]))
    ]);
    let (_, losses) = write(&json!([block("line_block", &lines)]));
    assert_eq!(losses, ["/0/0/0", "/0/1/0", "/0/1/0/1"]);
}

#[test]
fn it_hides_no_loss_on_its_own_line_and_names_no_node_that_reads_back() {
    let broken = block(
        "emphasis",
        &json!([text("a"), { "type": "soft_break" }, text("b")]),
    );
    let note = block("inline_footnote", &json!([text("x")]));
    let noted = json!({ "type": "link", "href": "u", "children": [note] });
    let code = json!({ "type": "code", "value": "c" });
    for (first, expected) in [
        (noted, vec!["/0/0/0", "/0/0/2", "/0/0/2/1"]),
        (code, vec!["/0/0/2", "/0/0/2/1"]),
    ] {
        let line = block("line", &json!([first, text(" q "), broken]));
        let (_, losses) = write(&json!([block("line_block", &json!([line]))]));
        assert_eq!(losses, expected);
    }
}

#[test]
fn a_no_break_space_that_a_line_comment_takes_is_reported_once() {
    let comment = json!({ "type": "comment", "form": "line", "value": "c" });
    let children = json!([comment, { "type": "non_breaking_space" }]);
    let (_, losses) = write(&json!([block("paragraph", &children)]));
    assert_eq!(losses, ["/0/0", "/0/1"]);
}
