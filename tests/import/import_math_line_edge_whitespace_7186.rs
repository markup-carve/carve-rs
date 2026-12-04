//! Expected of carve#7186 (port of carve-js#5977): C2-M-117 drops spaces and
//! tabs at a line edge of a math value and reports it as a hint.
use crate::common;

use carve::Options;
use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions};
use common::parse_json;
use serde_json::Value;

const MATHML: &str = "<p><math display=\"block\"><semantics><mi>x</mi><annotation encoding=\"application/x-tex\">a\n  b</annotation></semantics></math></p>";

fn import(input: &str, format: ImportFormat) -> api::Imported {
    let opts = {
        let mut value = ImportOptions::default();
        value.math = format != ImportFormat::Html;
        value
    };
    Carve::new()
        .import_from(input, format, &opts, &LossOptions::default())
        .expect("import")
}

fn children(tree: &api::Tree) -> Value {
    parse_json(&api::encode_tree_with(tree, {
        let mut value = api::EncodeOptions::default();
        value.positions = false;
        value
    }))["children"]
        .clone()
}

fn reads_back(got: &api::Imported) {
    let back = api::parse(got.source.as_str(), &Options::default()).expect("parse");
    assert_eq!(children(&back), children(&got.tree), "{:?}", got.source);
}

fn codes(got: &api::Imported) -> Vec<String> {
    got.diagnostics.iter().map(|d| d.code.to_string()).collect()
}

#[test]
fn math_with_whitespace_at_a_line_edge_imports_without_a_loss() {
    let aligned = "$$`\\begin{aligned}\na &= b\n\\end{aligned}`\n";
    let env = "$$\n\\begin{aligned}\n  a &= b\n\\end{aligned}\n$$\n";
    let cases = [
        (ImportFormat::Gfm, env, aligned),
        (ImportFormat::Markdown, env, aligned),
        (
            ImportFormat::Html,
            "<p><span class=\"math display\">\\[\\begin{aligned}\n  a &= b\n\\end{aligned}\\]</span></p>",
            aligned,
        ),
        (
            ImportFormat::Html,
            "<p><span class=\"math display\">\\[a \nb\\]</span></p>",
            "$$`a\nb`\n",
        ),
        (
            ImportFormat::Html,
            "<p>x <span class=\"math inline\">\\(a\n\tb\\)</span> y</p>",
            "x $`a\nb` y\n",
        ),
        (ImportFormat::Html, MATHML, "$$`a\nb`\n"),
    ];
    for (format, input, source) in cases {
        let got = import(input, format);
        assert_eq!(got.source, source, "{format:?} {input:?}");
        assert!(
            got.diagnostics
                .iter()
                .all(|d| d.channel != "render-loss" || d.severity == "hint"),
            "{format:?} {input:?}: {:?}",
            got.diagnostics
        );
        if format == ImportFormat::Html {
            assert_eq!(codes(&got), ["import-whitespace-normalized"], "{input:?}");
        }
        reads_back(&got);
    }
}

#[test]
fn a_space_a_backslash_escapes_before_a_line_feed_stays() {
    for (formula, value, reported) in [
        ("a\\ \nb", "a\\ \nb", false),
        ("a\\  \nb", "a\\ \nb", true),
        ("a\\\\ \nb", "a\\\\\nb", true),
    ] {
        let input = format!("<p><span class=\"math display\">\\[{formula}\\]</span></p>");
        let got = import(&input, ImportFormat::Html);
        assert_eq!(
            children(&got.tree)[0]["children"][0]["value"],
            value,
            "{formula:?}"
        );
        let want: &[&str] = if reported {
            &["import-whitespace-normalized"]
        } else {
            &[]
        };
        assert_eq!(codes(&got), want, "{formula:?}");
        reads_back(&got);
    }
}

#[test]
fn spaces_at_the_ends_of_the_value_stay() {
    let got = import(
        "<p><span class=\"math display\">\\[ a\nb \\]</span></p>",
        ImportFormat::Html,
    );
    assert_eq!(children(&got.tree)[0]["children"][0]["value"], " a\nb ");
    assert!(got.diagnostics.is_empty(), "{:?}", got.diagnostics);
}
