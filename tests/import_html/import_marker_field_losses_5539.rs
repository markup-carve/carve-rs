//! C2-W-011: a definition term, a definition description and a caption report the fields written
//! for them, also when the importer's facts let a write without such nodes skip the search (carve-rs#5539).
use carve::api::{ImportOptions, import_document};

fn unspellable(html: &str) -> Vec<String> {
    let imported = import_document(html, &ImportOptions::default()).unwrap();
    imported
        .diagnostics
        .iter()
        .filter(|e| e.code == "field-unspellable")
        .map(|e| e.message.clone())
        .collect()
}

#[test]
fn marker_nodes_report_their_written_fields() {
    let cases = [
        (
            r#"<dl><dt lang="de">a</dt><dd>b</dd></dl>"#,
            "field lang of a definition_term",
        ),
        (
            r#"<dl><dt>a</dt><dd dir="rtl">b</dd></dl>"#,
            "field dir of a definition_description",
        ),
        (
            r#"<table><caption lang="de">c</caption><tr><td>x</td></tr></table>"#,
            "field lang of a caption",
        ),
    ];
    for (html, wanted) in cases {
        let found = unspellable(html);
        assert!(
            found.iter().any(|m| m.contains(wanted)),
            "{html}: {found:?}"
        );
    }
}

#[test]
fn a_table_without_marker_nodes_reports_none() {
    let html =
        r#"<table><tr><th lang="de">k</th></tr><tr><td><strong>v</strong></td></tr></table>"#;
    assert!(
        unspellable(html)
            .iter()
            .all(|m| !m.contains("definition") && !m.contains("caption")),
        "{html}"
    );
}
