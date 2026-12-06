//! Port of carve-php 0.1.18
//! tests/TestCase/Converter/AnUnreferencedEndnotesSectionKeepsItsTextTest.php.
use carve::api::{self, ImportOptions};
use std::fmt::Write as _;

fn import(html: &str) -> (String, Vec<String>) {
    let got = api::import_document(html, &ImportOptions::default()).unwrap();
    let codes = got.diagnostics.iter().map(|d| d.code.to_string()).collect();
    (got.source, codes)
}

#[test]
fn five_hundred_listless_variants_keep_every_paragraph() {
    for i in 0..500 {
        let count = i % 5 + 1;
        let marker = if i % 2 == 0 {
            "role=\"doc-endnotes\""
        } else {
            "class=\"footnotes\""
        };
        let mut inner = String::new();
        for j in 0..count {
            write!(&mut inner, "<p>v{i}-{j}</p>").unwrap();
        }
        let section = format!("<section {marker}>{inner}</section>");
        let html = match (i / 10) % 5 {
            0 => section,
            1 => format!("<div>{section}</div>"),
            2 => format!("<blockquote>{section}</blockquote>"),
            3 => format!("<p>before</p>{section}<p>after</p>"),
            _ => format!("<section>{section}</section>"),
        };
        let (source, codes) = import(&html);
        for j in 0..count {
            assert!(source.contains(&format!("v{i}-{j}")), "{html}: {source}");
        }
        assert!(
            !codes.iter().any(|c| c == "import-structure-repaired"),
            "{html}: {codes:?}"
        );
    }
}
