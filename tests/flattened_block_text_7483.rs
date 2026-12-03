//! carve#7483, carve#7484: the text of a block in a caption or a cell keeps its escapes and all of its parts.

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};
use serde_json::{Value, json};

fn source(html: &str) -> String {
    Carve::new()
        .import_from(
            html,
            ImportFormat::Html,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

fn figure(caption: &str) -> String {
    source(&format!(
        "<figure><img src=i alt=x><figcaption>{caption}</figcaption></figure>"
    ))
}

fn cell(content: &str) -> String {
    source(&format!("<table><tr><td>{content}</td></tr></table>"))
}

fn written(blocks: &Value) -> (String, Vec<String>) {
    let tree = json!({ "type": "document", "astVersion": "2.0", "children": blocks });
    let tree = api::decode_tree(&tree.to_string()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let paths = result.diagnostics.into_iter().filter_map(|e| e.path);
    (result.output, paths.collect())
}

#[test]
fn literal_text_keeps_its_escapes() {
    // The last column is the text in a cell.
    for (html, text, in_cell) in [
        ("<ul><li>*a*</li></ul>", r"\*a*", r"\*a*"),
        ("<p>*a</p><p>b*</p>", r"\*a b*", r"\*a b*"),
        ("<ul><li>`a</li><li>b`</li></ul>", r"\`a b`", r"\`a b\`"),
        (
            "<ul><li>[a</li><li>b](u)</li></ul>",
            r"\[a b](u)",
            r"\[a b](u)",
        ),
        (
            "<ul><li><b>a</b></li><li>*b*</li></ul>",
            r"*a* \*b*",
            r"*a* \*b*",
        ),
        ("<pre>*a*</pre>", r"\*a*", r"\*a*"),
    ] {
        assert_eq!(figure(html), format!("![x](i)\n^ {text}\n"), "{html}");
        assert_eq!(cell(html), format!("| {in_cell} |\n"), "{html}");
    }
}

#[test]
fn every_part_of_a_block_is_kept() {
    for (html, text) in [
        ("<pre>x = 1</pre>", "x = 1"),
        ("<pre>a\n\n  b\n</pre>", "a b"),
        (
            "<aside class=\"admonition note\"><p class=\"admonition-title\">T</p><p>b</p></aside>",
            "T b",
        ),
        (
            "<table><caption>K</caption><tr><td>A</td></tr></table>",
            "K A",
        ),
        (
            "<figure><img src=j alt=y><figcaption>K</figcaption></figure>",
            "![y](j) K",
        ),
        (
            "<figure><pre>x</pre><figcaption>K</figcaption></figure>",
            "x K",
        ),
        ("<ul><li>A<pre>x</pre></li></ul>", "A x"),
    ] {
        assert_eq!(figure(html), format!("![x](i)\n^ {text}\n"), "{html}");
        assert_eq!(cell(html), format!("| {text} |\n"), "{html}");
    }
    assert_eq!(figure("<hr>"), "![x](i)\n");
}

#[test]
fn what_ends_a_line_in_a_cell_is_a_space() {
    assert_eq!(
        cell("<ul><li>a<em>b<br>c</em></li><li>d<br>e</li></ul>"),
        "| a{/b c/} d e |\n"
    );
    for (node, field) in [
        (json!({"type": "comment", "form": "line", "value": "k"}), ""),
        (
            json!({"type": "hard_break", "attrs": {"id": "x"}}),
            "/attrs",
        ),
    ] {
        let paragraph = json!({"type": "paragraph", "children": [
            {"type": "text", "value": "a"}, node, {"type": "text", "value": "b"}]});
        let cell = json!({"type": "table_cell", "header": false, "children": [paragraph]});
        let table = json!({"type": "table", "columns": [{"type": "table_column"}], "children": [
            {"type": "table_body", "children": [{"type": "table_row", "children": [cell]}]}]});
        let path = "/children/0/children/0/children/0/children/0";
        assert_eq!(
            written(&json!([table])),
            (
                "| a b |\n".into(),
                vec![path.into(), format!("{path}/children/0/children/1{field}")]
            )
        );
    }
}

#[test]
fn a_label_and_raw_content_are_kept() {
    let text = |value: &str| json!({"type": "text", "value": value});
    let blocks = json!([
        {"type": "div", "groupLabel": "*L*", "title": [text("/T/")],
            "children": [{"type": "paragraph", "children": [text("a ")]}]},
        {"type": "raw_block", "format": "html", "value": "<i>\n"},
    ]);
    let image = json!({"type": "paragraph", "role": "image",
        "children": [{"type": "image", "src": "i", "alt": "x"}],
        "caption": {"type": "caption", "children": blocks}});
    let at = "/children/0/caption";
    assert_eq!(
        written(&json!([image])),
        (
            "![x](i)\n^ \\*L* \\/T/ a `<i>`{=html}\n".into(),
            vec![
                at.into(),
                format!("{at}/children/0"),
                format!("{at}/children/0/children/0"),
                format!("{at}/children/1"),
            ]
        )
    );
}

#[test]
fn a_caret_behind_the_mark_of_a_caption_starts_no_line() {
    assert_eq!(figure("^ a"), "![x](i)\n^ ^ a\n");
    assert_eq!(figure("<pre>^ a</pre>"), "![x](i)\n^ ^ a\n");
    assert_eq!(figure("b<br>^ a"), "![x](i)\n^ b\\\n  \\^ a\n");
}
