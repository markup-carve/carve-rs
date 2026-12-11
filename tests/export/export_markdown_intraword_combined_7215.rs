//! Port of carve-js#6012: combined marks use a three-star run when GFM reads the same tree.

use carve::api::{self, ParseOptions, json::call};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn md(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

fn marks(source: &str) -> Vec<String> {
    fn walk(node: &Value, out: &mut Vec<String>) {
        let name = match node["type"].as_str() {
            Some("emphasis") => Some("emphasis"),
            Some("strong") => Some("strong"),
            _ => None,
        };
        if let Some(name) = name {
            out.push(format!("+{name}"));
        }
        for child in node["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
        if let Some(name) = name {
            out.push(format!("-{name}"));
        }
    }

    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let tree: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    let mut out = Vec::new();
    walk(&tree, &mut out);
    out
}

fn gfm_source(markdown: &str) -> String {
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": markdown}).to_string(),
    ))
    .unwrap();
    result["ok"]["source"].as_str().unwrap_or("").to_string()
}

fn check_tree(source: &str) {
    let output = md(source);
    assert_eq!(
        marks(&gfm_source(&output)),
        marks(source),
        "{source:?}: {output:?}"
    );
}

#[test]
fn restores_the_01_intraword_spelling() {
    assert_eq!(md("a{/*y*/}b"), "a***y***b\n");
    check_tree("a{/*y*/}b");
}

#[test]
fn joined_neighbors_stay_unambiguous() {
    for (source, expected) in [
        ("{/{*x*}/}{/{*y*}/}", "***x***<em>**y**</em>\n"),
        ("a {/{*x*}/}{/y/}", "a ***x***<em>y</em>\n"),
    ] {
        assert_eq!(md(source), expected, "{source}");
        check_tree(source);
    }
}

#[test]
fn keeps_multiple_strong_children_and_container_shapes() {
    for source in [
        "# a{/*y*/}b",
        "> a{/*y*/}b",
        "- a{/*y*/}b",
        "a{/*y*/}b and c{/*z*/}d",
        "a{/*y*/}b{/q/}",
        "{/outer {/*y*/}b/}",
        "a{/{*x*}y{*z*}/}b",
        "a{/{*x*}y/}b",
        "a{/x{*y*}/}b",
        "a{/{*x*}{*z*}/}b",
    ] {
        check_tree(source);
    }
}

#[test]
fn neighboring_text_and_content_variants_read_back() {
    let before = ["a", "word", "3", "é", "x_", "x.", "x!", "x ", "(", "q/r"];
    let after = ["b", "word", "4", "é", "_x", ".x", "!x", " x", ")", "r/q"];
    let content = [
        "y", "long", "42", "é", "a b", "x!", "(q)", "q?r", "x_2", "one two",
    ];
    let mut checked = 0;
    for left in before {
        for right in after {
            for inner in content {
                check_tree(&format!("{left}{{/*{inner}*/}}{right}"));
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1000);
}
