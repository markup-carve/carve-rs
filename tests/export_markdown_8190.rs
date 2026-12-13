use carve::api::{self, ParseOptions, RenderOptions, json::call};
use carve::export::{self, ExportOptions};
use regex::Regex;
use serde::Deserialize;
use serde_json::json;
use std::sync::LazyLock;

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

fn reimported(markdown: &str) -> String {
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
fn edge_nested_marks_8190() {
    let rows = [
        ("*a /b/*", "**a *b***\n"),
        ("/a *b*/", "*a **b***\n"),
        ("*/a/ b*", "***a* b**\n"),
        ("/*a* b/", "***a** b*\n"),
        ("*a, /b./*", "**a, *b.***\n"),
        ("*a \"/b/\"*", "**a “*b*”**\n"),
        ("*\"/b/*", "**“*b***\n"),
        ("{*{/b/}.{/✅b/}*}", "***b*.<em>✅b</em>**\n"),
        ("{*{/b/}*}", "**<em>b</em>**\n"),
        ("{*a {/b/} *}", "**a <em>b</em>**\n"),
        ("{/ {*b*} /}", "***b***\n"),
    ];
    for (source, expected) in rows {
        assert_eq!(md(source), expected, "{source}");
        assert_eq!(marks(&reimported(expected)), marks(source), "{source}");
    }
}

/// The carve-js and carve-php variants: outer and inner mark, the text beside, the inner word, what follows, container.
fn variants() -> Vec<String> {
    let sides = [
        "a", "a ", "a, ", "(", "\"", "a b ", "7 ", "x(", " ", ".", "a✅",
    ];
    let words = ["b", "b.", "(b)", "b c", "b_c", "✅b", "b€", "«b»"];
    let outsides = ["", " z", "z", ".", " {/q/}"];
    let containers = ["", "> ", "- "];
    let mut sources = Vec::new();
    for (outer, inner) in [('*', '/'), ('/', '*')] {
        for side in sides {
            let reversed: String = side.chars().rev().collect();
            for word in words {
                let nested = format!("{{{inner}{word}{inner}}}");
                for outside in outsides {
                    for container in containers {
                        sources.push(format!(
                            "{container}{{{outer}{side}{nested}{outer}}}{outside}"
                        ));
                        sources.push(format!(
                            "{container}{{{outer}{nested}{reversed}{outer}}}{outside}"
                        ));
                    }
                }
            }
        }
    }
    sources
}

#[test]
fn generated_variants_keep_the_hierarchy_8190() {
    let sources = variants();
    assert_eq!(sources.len(), 5280);
    for source in sources {
        let tree = marks(&source);
        let exported = md(&source);
        assert_eq!(marks(&reimported(&exported)), tree, "{source}");
        let again = md(&reimported(&exported));
        assert_eq!(marks(&reimported(&again)), tree, "{source}");
        assert_eq!(md(&reimported(&again)), again, "{source}");
    }
}
