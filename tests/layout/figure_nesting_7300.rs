//! carve#7300 (C2-M-043, C2-M-118): the spec cases of carve#7312, copied until
//! the spec pin reaches that commit.
use crate::common;

use carve::api::{self, Entry, ImportOptions};
use common::{parse_json, sorted};
use serde_json::Value;

fn line_column(input: &str, offset: usize) -> (u64, u64) {
    let before = input.get(..offset).unwrap_or(input);
    let line = before.matches('\n').count() as u64 + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = before.get(start..).unwrap_or("").chars().count() as u64 + 1;
    (line, column)
}

fn located(entry: &Entry, html: &str) -> (String, Option<(u64, u64)>) {
    let at = entry.range.map(|r| line_column(html, r.start_offset));
    (entry.code.to_string(), at)
}

#[test]
fn figure_nesting_cases_import_as_the_spec_states() {
    let path = format!(
        "{}/tests/data/figure_nesting_7300.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let data = parse_json(&std::fs::read_to_string(path).unwrap());
    let cases = data["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 13);
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let html = case["html"].as_str().unwrap();
        let expected = &case["expected"];
        let imported = api::import_document(html, &ImportOptions::default())
            .unwrap_or_else(|e| panic!("{id}: refused: {e}"));
        if let Some(want) = expected.get("children") {
            let got = parse_json(&api::encode_tree_with(&imported.tree, {
                let mut value = api::EncodeOptions::default();
                value.positions = false;
                value
            }))["children"]
                .clone();
            assert_eq!(sorted(want), sorted(&got), "{id} children");
        }
        if let Some(want) = expected["carve"].as_str() {
            assert_eq!(imported.source, want, "{id} source");
        }
        let repaired: Vec<_> = imported
            .diagnostics
            .iter()
            .filter(|d| d.code == "import-structure-repaired")
            .map(|d| located(d, html))
            .collect();
        let want: Vec<_> = expected["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| {
                d.as_str().or_else(|| d["code"].as_str()) == Some("import-structure-repaired")
            })
            .collect();
        assert_eq!(repaired.len(), want.len(), "{id}: {repaired:?}");
        for (got, want) in repaired.iter().zip(&want) {
            if let (Some(line), Some(column)) = (want["line"].as_u64(), want["column"].as_u64()) {
                assert_eq!(got.1, Some((line, column)), "{id}: {repaired:?}");
            }
        }
        if expected["diagnosticsComplete"] == Value::Bool(true) {
            assert!(
                expected["diagnostics"]
                    .as_array()
                    .is_some_and(|d| d.len() == imported.diagnostics.len()),
                "{id}: {:?}",
                imported.diagnostics
            );
        }
    }
}

#[test]
fn a_figure_group_keeps_the_heading_reference_probe_working() {
    let html = concat!(
        r##"<section id="T"><h2>T</h2><p><a href="#T" data-carve-ref="T">x</a></p></section>"##,
        r#"<figure class="carve-figure-group"><figure class="carve-figure-panel"><p>p</p>"#,
        r#"</figure><figcaption>G</figcaption></figure>"#,
    );
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert_eq!(
        imported.source,
        "{#T}\n== T\n\n[x][T]\n\n:::: figure\n{.figure}\n:::\np\n:::\n::::\n^ G\n"
    );
}
