//! carve#7327 (C2-M-061, C2-M-064, C2-M-082): ordinary blocks inside an HTML
//! endnotes section survive import. CC-2754 is copied until the spec pin
//! reaches it.
use crate::common;

use carve::api::{self, ImportOptions};
use common::{parse_json, sorted};

fn imported(section: &str) -> (String, Vec<String>) {
    let html = format!(
        r##"<p>Ref<a role="doc-noteref" href="#fn1">1</a></p><section role="doc-endnotes">{section}</section>"##
    );
    let result = api::import_document(&html, &ImportOptions::default()).unwrap();
    let codes = result
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    (result.source, codes)
}

const LIST: &str = r#"<ol><li id="fn1"><p>Note</p></li></ol>"#;

#[test]
fn the_spec_case_imports_as_stated() {
    let path = format!(
        "{}/tests/data/endnotes_content_7327.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let data = parse_json(&std::fs::read_to_string(path).unwrap());
    let cases = data["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1);
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let expected = &case["expected"];
        let result =
            api::import_document(case["html"].as_str().unwrap(), &ImportOptions::default())
                .unwrap_or_else(|e| panic!("{id}: refused: {e}"));
        let got = parse_json(&api::encode_tree_with(&result.tree, {
            let mut value = api::EncodeOptions::default();
            value.positions = false;
            value
        }))["children"]
            .clone();
        assert_eq!(sorted(&expected["children"]), sorted(&got), "{id} children");
        assert_eq!(result.source, expected["carve"].as_str().unwrap(), "{id}");
        assert!(
            result.diagnostics.is_empty(),
            "{id}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn ordinary_blocks_on_both_sides_of_the_list_keep_their_order() {
    let (source, codes) = imported(&format!("<p>Before</p><hr>{LIST}<p>After</p>"));
    assert_eq!(source, "Ref[^1]\n\nBefore\n\nAfter\n\n[^1]: Note\n");
    assert_eq!(codes, Vec::<String>::new());
}

#[test]
fn the_renderer_heading_is_dropped_and_a_following_paragraph_kept() {
    let (source, codes) = imported(&format!("<h2>Notes</h2><p>Visible</p><hr>{LIST}"));
    assert_eq!(source, "Ref[^1]\n\nVisible\n\n[^1]: Note\n");
    assert_eq!(codes, Vec::<String>::new());
}

#[test]
fn content_stands_ahead_of_a_titled_note_placement() {
    let (source, codes) = imported(&format!(
        r#"<p class="admonition-title">Notes</p><p>Visible</p><hr>{LIST}"#
    ));
    assert_eq!(
        source,
        "Ref[^1]\n\nVisible\n\n::: footnotes \"Notes\"\n\n:::\n\n[^1]: Note\n"
    );
    assert_eq!(codes, Vec::<String>::new());
}
