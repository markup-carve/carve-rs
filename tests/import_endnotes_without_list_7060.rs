//! Port of carve-php 0.1.18
//! tests/TestCase/Converter/AnUnreferencedEndnotesSectionKeepsItsTextTest.php.
use carve::api::{self, ImportOptions};
use std::fmt::Write as _;

fn import(html: &str) -> (String, Vec<String>) {
    let got = api::import_document(html, &ImportOptions::default()).unwrap();
    let codes = got.diagnostics.iter().map(|d| d.code.clone()).collect();
    (got.source, codes)
}

#[test]
fn listless_endnotes_section_keeps_ordinary_content() {
    let (source, codes) = import("<section role=\"doc-endnotes\"><p>x</p></section>");
    assert_eq!(source, "x\n");
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn headingless_endnotes_section_reports_ignored_heading_carrier() {
    // Follow-up to the 0.1.18 no-list content assertion; C2-H-184/186 and C2-M-009.
    let (source, codes) = import(
        "<section role=\"doc-endnotes\" data-carve-explicit-id=\"\"><p>x</p></section>",
    );
    assert_eq!(source, "x\n");
    assert_eq!(codes, ["import-carrier-ignored"]);
}

#[test]
fn both_markers_keep_children_in_place() {
    for marker in ["role=\"doc-endnotes\"", "class=\"footnotes\""] {
        let html =
            format!("<p>before</p><section {marker}><p>one</p><p>two</p></section><p>after</p>");
        let (source, codes) = import(&html);
        assert_eq!(source, "before\n\none\n\ntwo\n\nafter\n", "{html}");
        assert!(codes.is_empty(), "{html}: {codes:?}");
    }
}

#[test]
fn heading_and_attributes_are_preserved() {
    let (source, codes) =
        import("<section role=\"doc-endnotes\" id=\"keep\"><h2>Title</h2><p>x</p></section>");
    assert_eq!(source, "{#keep}\n== Title\n\nx\n");
    assert!(!codes.iter().any(|c| c == "import-structure-repaired"));

    let (source, codes) = import("<section role=\"doc-endnotes\" id=\"keep\"><p>x</p></section>");
    assert_eq!(source, "{#keep}\n:::\nx\n:::\n");
    assert!(codes.is_empty(), "{codes:?}");

    let (source, codes) = import("<section class=\"footnotes extra\"><p>x</p></section>");
    assert_eq!(source, "::: extra\nx\n:::\n");
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn ordered_list_still_supplies_footnotes() {
    let html = "<p>a<a href=\"#fn1\" role=\"doc-noteref\">1</a></p><section role=\"doc-endnotes\"><ol><li id=\"fn1\"><p>note</p></li></ol></section>";
    let (source, codes) = import(html);
    assert!(source.contains("[^1]: note"), "{source}");
    assert!(!codes.iter().any(|c| c == "import-structure-repaired"));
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
