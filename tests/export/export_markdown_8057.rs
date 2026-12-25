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
    gfm: String,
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

fn marks(source: &str) -> Vec<String> {
    static MARKS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"</?(?:em|strong)>").expect("fixed mark pattern"));
    let html = api::render(source, &RenderOptions::default()).expect("valid test data");
    MARKS
        .find_iter(&html)
        .map(|m| m.as_str().to_string())
        .collect()
}

#[test]
fn shared_punctuation_rows_8057() {
    let rows: Vec<Row> = serde_json::from_str(include_str!(
        "../data/markdown-nested-punctuation-8057.json"
    ))
    .expect("valid test data");
    assert_eq!(rows.len(), 10);
    for row in rows {
        assert_eq!(md(&row.source), row.markdown, "{}", row.name);
        assert_eq!(md(&imported_source(&row.gfm)), row.markdown, "{}", row.name);
    }
}

#[test]
fn erased_control_characters_keep_html_boundary_8057() {
    assert_eq!(md("{*\u{7f}{/b/}\u{7f}*}"), "**<em>b</em>**\n");
}

#[test]
fn whitespace_only_neighbors_keep_html_boundary_8057() {
    assert_eq!(md("{* {/b/} *}"), "**<em>b</em>**\n");
    assert_eq!(md("{*\u{a0}{/b/}\u{a0}*}"), "\u{a0}**<em>b</em>**\u{a0}\n");
}

#[test]
fn combining_mark_after_run_keeps_html_boundary_8057() {
    let source = "{*a {/b/}\u{345} c*}";
    let markdown = md(source);
    assert_eq!(markdown, "**a <em>b</em>\u{345} c**\n");
}

#[test]
fn punctuation_variants_read_back_8057() {
    let lefts = [" ", " (", ", ", " \"", ": "];
    let rights = [", ", ") ", ". ", ": ", "\" "];
    let containers = ["", "> ", "- "];
    let words = ["b", "b_c", "7", "word"];
    for at in 0..1200 {
        let outer = if at % 2 == 0 { "*" } else { "**" };
        let inner = if outer == "*" { "**" } else { "*" };
        let left = lefts[(at / 2) % lefts.len()];
        let right = rights[(at / 10) % rights.len()];
        let container = containers[(at / 50) % containers.len()];
        let word = words[(at / 150) % words.len()];
        let tail = if at / 600 == 0 { "" } else { "!" };
        let source = format!("{container}{outer}a{left}{inner}{word}{inner}{right}c{outer}{tail}");
        let imported = imported_source(&source);
        let output = md(&imported);
        let back = imported_source(&output);
        assert_eq!(md(&back), output, "{source:?}");
        assert_eq!(marks(&back), marks(&imported), "{source:?}");
    }
}
