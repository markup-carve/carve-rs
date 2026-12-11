//! Markdown export keeps the source mark hierarchy (carve#7048), writes the right of two touching
//! delimiter runs as HTML (carve-js#5822, carve#2045) and flattens a code block in a table cell to
//! its text (carve-js#5814). Ports of carve-php 0.1.18
//! `tests/TestCase/Renderer/MarkdownNestedEmphasisTest.php::testMarkdownPreservesNestedEmphasis`
//! and carve-js 0.1.17 `test/adjacent-markdown-runs-merge.test.ts` and
//! `test/a-block-cell-contributes-content-not-spelling.test.ts`.

use carve::api::{self, ParseOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};
use std::fmt::Write as _;

fn md(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

fn gfm_source(markdown: &str) -> String {
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": markdown}).to_string(),
    ))
    .unwrap();
    result["ok"]["source"].as_str().unwrap_or("").to_string()
}

/// The emphasis and strong nesting of a tree, as `+emph +strong -strong -emph`.
fn marks(node: &Value, out: &mut Vec<String>) {
    let name = match node["type"].as_str() {
        Some("emphasis") => Some("emph"),
        Some("strong") => Some("strong"),
        _ => None,
    };
    if let Some(name) = name {
        out.push(format!("+{name}"));
    }
    for child in node["children"].as_array().into_iter().flatten() {
        marks(child, out);
    }
    if let Some(name) = name {
        out.push(format!("-{name}"));
    }
}

fn mark_tree(source: &str) -> Vec<String> {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let tree: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    let mut out = Vec::new();
    marks(&tree, &mut out);
    out
}

#[test]
fn nested_marks_keep_the_authored_hierarchy_7048() {
    assert_eq!(md("{*{/{/x/}/}*}"), "**<em>*x*</em>**\n");
}

#[test]
fn nested_marks_read_back_with_their_hierarchy_across_500_shapes_7048() {
    let chain_marks = ['*', '/', '/', '*', '/'];
    let words = ["x", "word", "two words", "alpha", "42"];
    let mut variants = 0;
    for depth in 2..=5 {
        for mask in 0..25 {
            for word in words {
                let chain: Vec<char> = (0..depth)
                    .map(|at| chain_marks[(mask + at * 2) % chain_marks.len()])
                    .collect();
                let mut source = String::from(if mask % 2 == 0 { "a " } else { "" });
                for mark in &chain {
                    source.push('{');
                    source.push(*mark);
                }
                write!(source, "{word}{mask}").unwrap();
                for mark in chain.iter().rev() {
                    source.push(*mark);
                    source.push('}');
                }
                if mask % 3 == 0 {
                    source.push_str(" z");
                }
                let markdown = md(&source);
                assert_eq!(
                    mark_tree(&gfm_source(&markdown)),
                    mark_tree(&source),
                    "{source:?} exported as {markdown:?}"
                );
                variants += 1;
            }
        }
    }
    assert_eq!(variants, 500);
}

#[test]
fn the_right_of_two_touching_runs_takes_its_element_5822() {
    for (source, expected) in [
        ("a {/x/}{/y/}", "a *x*<em>y</em>\n"),
        ("a {*x*}{*y*}", "a **x**<strong>y</strong>\n"),
        ("a {~x~}{~y~}", "a ~~x~~<del>y</del>\n"),
        ("{/x/}{/y/}{/z/}", "*x*<em>y</em>*z*\n"),
        ("{~x~}{~y~}{~z~}", "~~x~~<del>y</del>~~z~~\n"),
        ("{~x!~}{~y~}", "~~x!~~<del>y</del>\n"),
    ] {
        assert_eq!(md(source), expected, "{source:?}");
    }
}

fn cell_tree(blocks: &Value) -> api::Tree {
    let tree = api::parse("|= H |\n| x |", &ParseOptions::default()).unwrap();
    let mut tree: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    let body = tree["children"][0]["children"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|section| section["type"] == "table_body")
        .unwrap();
    body["children"][0]["children"][0]["children"] = blocks.clone();
    api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default()).unwrap()
}

fn cell_markdown(blocks: &Value) -> String {
    export::to_markdown(&cell_tree(blocks), &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn a_code_block_cell_exports_its_text_5814() {
    let blocks = json!([{"type": "code_block", "value": "first\nsecond\n", "syntax": "js"}]);
    let markdown = cell_markdown(&blocks);
    assert_eq!(markdown, "| H |\n| --- |\n| first second |\n");
    assert_eq!(gfm_source(&markdown), "|= H |\n| first second |\n");
}

#[test]
fn code_block_cell_text_reads_back_across_500_shapes_5814() {
    let mut variants = 0;
    for word in 0..25 {
        for shape in 0..20 {
            let first = format!("first{word}");
            let second = format!("second{shape}");
            let mut blocks = Vec::new();
            let mut expected = Vec::new();
            if shape % 2 == 0 {
                blocks.push(
                    json!({"type": "paragraph", "children": [{"type": "text", "value": "before"}]}),
                );
                expected.push("before".to_string());
            }
            blocks.push(json!({"type": "code_block", "value": format!("{first}\n{second}\n"), "syntax": format!("lang{shape}")}));
            expected.push(first);
            expected.push(second);
            if shape % 3 == 0 {
                blocks.push(
                    json!({"type": "paragraph", "children": [{"type": "text", "value": "after"}]}),
                );
                expected.push("after".to_string());
            }
            let expected = expected.join(" ");
            let markdown = cell_markdown(&Value::Array(blocks));
            assert_eq!(
                markdown,
                format!("| H |\n| --- |\n| {expected} |\n"),
                "{word}/{shape}"
            );
            assert_eq!(
                gfm_source(&markdown),
                format!("|= H |\n| {expected} |\n"),
                "{word}/{shape}"
            );
            variants += 1;
        }
    }
    assert_eq!(variants, 500);
}
