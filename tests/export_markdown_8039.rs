use carve::api::{self, ParseOptions, RenderOptions, json::call};
use carve::export::{self, ExportOptions};
use regex::Regex;
use serde::Deserialize;
use serde_json::json;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Row {
    name: String,
    source: String,
    markdown: String,
    gfm: Option<String>,
}

#[derive(Deserialize)]
struct Imported {
    source: String,
}

#[derive(Deserialize)]
struct ImportResponse {
    ok: Imported,
}

fn md(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).expect("valid test data");
    export::to_markdown(&tree, &ExportOptions::default())
        .expect("valid test data")
        .output
}

fn imported_source(markdown: &str) -> String {
    let result: ImportResponse = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": markdown}).to_string(),
    ))
    .expect("valid test data");
    result.ok.source
}

fn mark_tree(source: &str) -> Vec<String> {
    static MARKS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"</?(?:em|strong)>").expect("fixed mark pattern"));
    let html = api::render(source, &RenderOptions::default()).expect("valid test data");
    MARKS
        .find_iter(&html)
        .map(|m| m.as_str().to_string())
        .collect()
}

#[test]
fn shared_markdown_rows_8039() {
    let rows: Vec<Row> =
        serde_json::from_str(include_str!("data/markdown-nested-separated-8039.json"))
            .expect("valid test data");
    assert_eq!(rows.len(), 9);
    for row in rows {
        assert_eq!(md(&row.source), row.markdown, "{}", row.name);
        if let Some(gfm) = row.gfm {
            assert_eq!(md(&imported_source(&gfm)), row.markdown, "{}", row.name);
        }
    }
}

#[test]
fn unicode_word_boundary_matches_javascript_8039() {
    assert_eq!(md("{*aͅ {/b/} c*}"), "**aͅ <em>b</em> c**\n");
}

#[test]
fn nested_marks_read_back_across_1200_variants_8039() {
    let words = ["a", "word", "7", "alpha", "q"];
    let inners = ["b", "b_c", "x7", "two", "z"];
    let rights = ["c", "d_e", "9", "tail"];
    let containers = ["", "> ", "- "];
    for at in 0..1200 {
        let (outer, inner_mark) = if at % 2 == 0 { ('*', '/') } else { ('/', '*') };
        let left = words[(at / 2) % words.len()];
        let inner = inners[(at / 10) % inners.len()];
        let right = rights[(at / 50) % rights.len()];
        let container = containers[(at / 200) % containers.len()];
        let gap = if at / 600 % 2 == 0 { " " } else { "  " };
        let source = format!(
            "{container}{{{outer}{left}{gap}{{{inner_mark}{inner}{inner_mark}}}{gap}{right}{outer}}}"
        );
        let output = md(&source);
        assert_eq!(
            mark_tree(&imported_source(&output)),
            mark_tree(&source),
            "{source:?}: {output:?}"
        );
    }
}
