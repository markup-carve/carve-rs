//! carve#7528, C2-M-068: direct caption paragraphs have no block presentation role.

use carve::api::{self, ImportOptions};

fn imported(html: &str) -> (String, Vec<String>, serde_json::Value) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    let codes = result
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    let tree = carve::ast::owned::wire::to_value(result.tree.document()).expect("tree JSON");
    (result.source, codes, tree)
}

#[test]
fn image_only_table_and_figure_captions_are_spellable() {
    for (html, expected) in [
        (
            "<table><caption><img src=\"p.png\" alt=\"t\"></caption><tr><td>x</td></tr></table>",
            "| x |\n^ ![t](p.png)\n",
        ),
        (
            "<figure><img src=\"/i\" alt=\"i\"><figcaption><img src=\"/u\" alt=\"r\"></figcaption></figure>",
            "![i](/i)\n^ ![r](/u)\n",
        ),
        (
            "<table><caption><p><img src=\"p.png\" alt=\"t\"></p></caption><tr><td>x</td></tr></table>",
            "| x |\n^ ![t](p.png)\n",
        ),
        (
            "<figure><img src=\"/i\" alt=\"i\"><figcaption><p><img src=\"/u\" alt=\"r\"></p></figcaption></figure>",
            "![i](/i)\n^ ![r](/u)\n",
        ),
    ] {
        let (source, codes, tree) = imported(html);
        assert_eq!(source, expected, "{html}");
        assert!(codes.is_empty(), "{html}: {codes:?}");
        assert!(tree["children"][0]["caption"]["children"][0]["role"].is_null());
    }
}

#[test]
fn a_nested_captioned_image_keeps_its_role() {
    let html = "<figure><img src=\"outer\" alt=\"o\"><figcaption>\
        <figure><img src=\"inner\" alt=\"i\"><figcaption>inner cap</figcaption></figure>\
        </figcaption></figure>";
    let (_, _, tree) = imported(html);
    assert_eq!(
        tree["children"][0]["caption"]["children"][0]["role"],
        "image"
    );
}
