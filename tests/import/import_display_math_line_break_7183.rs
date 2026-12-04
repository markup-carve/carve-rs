//! Expected of carve#7183 (port of carve-js#5975): a math block is one
//! display math line (C2-B-198), so only a single-line formula gets the role.
use crate::common;

use carve::Options;
use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions};
use common::parse_json;
use serde_json::{Value, json};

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

fn tree_json(tree: &api::Tree) -> Value {
    parse_json(&api::encode_tree_with(tree, {
        let mut value = api::EncodeOptions::default();
        value.positions = false;
        value
    }))
}

#[test]
fn display_math_with_a_line_break_stays_an_ordinary_paragraph() {
    let inputs = [
        (ImportFormat::Gfm, "$$a\nb$$\n"),
        (ImportFormat::Markdown, "$$a\nb$$\n"),
        (ImportFormat::Gfm, "$$\na\nb\n$$\n"),
        (
            ImportFormat::Html,
            "<p><span class=\"math display\">\\[a\nb\\]</span></p>",
        ),
        (
            ImportFormat::Html,
            "<span class=\"math display\">\\[a\nb\\]</span>",
        ),
    ];
    for (format, input) in inputs {
        let got = import(input, format);
        assert_eq!(got.source, "$$`a\nb`\n", "{format:?} {input:?}");
        assert!(
            got.diagnostics.iter().all(|d| d.channel != "render-loss"),
            "{format:?} {input:?}: {:?}",
            got.diagnostics
        );
        let paragraph = &tree_json(&got.tree)["children"][0];
        assert_eq!(paragraph["type"], "paragraph", "{format:?} {input:?}");
        assert!(paragraph.get("role").is_none(), "{format:?} {input:?}");
        let back = &tree_json(
            &api::parse(got.source.as_str(), &Options::default()).expect("parse"),
        )["children"][0];
        assert_eq!(
            back,
            &json!({
                "type": "paragraph",
                "children": [{ "type": "math", "display": true, "value": "a\nb" }],
            }),
            "{format:?} {input:?}"
        );
    }
}

#[test]
fn single_line_display_math_keeps_the_role() {
    for format in [
        ImportFormat::Gfm,
        ImportFormat::Markdown,
        ImportFormat::Html,
    ] {
        let input = if format == ImportFormat::Html {
            "<p><span class=\"math display\">\\[a+b\\]</span></p>"
        } else {
            "$$a+b$$\n"
        };
        let paragraph = &tree_json(&import(input, format).tree)["children"][0];
        assert_eq!(paragraph["type"], "paragraph", "{format:?}");
        assert_eq!(paragraph["role"], "math", "{format:?}");
    }
}
