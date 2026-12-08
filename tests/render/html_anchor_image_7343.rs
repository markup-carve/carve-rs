//! carve#7343: a transparent anchor leaves its image child as an image paragraph.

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
fn list_image_inside_href_less_anchor_has_no_loss() {
    let (source, codes, tree) = imported("<ul><li><a><img src=\"i.png\" alt=\"a\"></a></li></ul>");
    assert_eq!(source, "- ![a](i.png)\n");
    assert!(codes.is_empty(), "{codes:?}");
    assert_eq!(
        tree["children"][0]["children"][0]["children"][0]["role"],
        "image"
    );
}

#[test]
fn transparent_anchor_image_in_other_flow_hosts() {
    for (html, source) in [
        (
            "<ol><li><a><img src=\"i.png\" alt=\"a\"></a></li></ol>",
            ". ![a](i.png)\n",
        ),
        (
            "<blockquote><a><img src=\"i.png\" alt=\"a\"></a></blockquote>",
            "> ![a](i.png)\n",
        ),
        (
            "<p><a><img src=\"i.png\" alt=\"a\"></a></p>",
            "![a](i.png)\n",
        ),
        (
            "<ul><li><a><img src=\"i.png\" alt=\"a\"></a><p>tail</p></li></ul>",
            "- ![a](i.png)\n\n  tail\n",
        ),
        (
            "<ul><li><a class=\"x\"><img src=\"i.png\" alt=\"a\"></a></li></ul>",
            "- [![a](i.png)]{.x}\n",
        ),
    ] {
        let (actual, codes, _) = imported(html);
        assert_eq!(actual, source, "{html}");
        assert!(codes.is_empty(), "{html}: {codes:?}");
    }
}

#[test]
fn shortcut_image_reference_stays_an_ordinary_paragraph() {
    let html = "<ul><li><a><img src=\"i.png\" alt=\"r\" data-carve-ref=\"r\" data-carve-ref-shortcut></a></li></ul>";
    let (source, codes, tree) = imported(html);
    assert_eq!(source, "- ![r]\n\n[r]: i.png\n");
    assert!(codes.is_empty(), "{codes:?}");
    assert!(tree["children"][0]["children"][0]["children"][0]["role"].is_null());
}
