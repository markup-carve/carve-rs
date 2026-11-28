//! carve#6975: an `<img>` without `src` keeps the image (C2-M-050), which the writer writes with an
//! empty destination and reports with `image-src-unknown` (C2-W-011).
mod common;

use carve::api::{self, ImportOptions, WriteOptions};
use common::parse_json;

fn import(html: &str) -> (String, String, Vec<String>) {
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let tree = parse_json(&api::encode_tree_with(
        &imported.tree,
        api::EncodeOptions { positions: false },
    ));
    let written = api::Carve::new()
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .unwrap();
    let codes = written
        .diagnostics
        .iter()
        .map(|e| e.code.to_string())
        .collect();
    (
        tree["children"][0]["children"].to_string(),
        written.output,
        codes,
    )
}

#[test]
fn an_image_without_src_keeps_its_fields() {
    let (tree, source, codes) = import(r#"<p>a <img alt="A" title="T" class="c"> b</p>"#);
    assert_eq!(
        tree,
        r#"[{"type":"text","value":"a "},{"alt":"A","attrs":{"classes":["c"]},"tooltip":"T","type":"image"},{"type":"text","value":" b"}]"#
    );
    assert_eq!(source, "a ![A]( \"T\"){.c} b\n");
    assert_eq!(codes, ["image-src-unknown"]);
}

#[test]
fn a_denied_src_still_gives_the_alt_text() {
    let (_, source, _) = import(r#"<p><img src="javascript:x" alt="A"></p>"#);
    assert_eq!(source, "A\n");
}

#[test]
fn neither_alt_nor_src_reports_both() {
    let (_, source, codes) = import("<p><img></p>");
    assert_eq!(source, "![]()\n");
    assert_eq!(codes, ["image-alt-unknown", "image-src-unknown"]);
}
