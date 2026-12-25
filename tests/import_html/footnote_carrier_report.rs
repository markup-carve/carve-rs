//! C2-M-009: a footnote carrier on an element that is no footnote is reported.

use carve::api::{Carve, ImportFormat, ImportOptions, RenderOptions, render};

#[test]
fn a_footnote_carrier_on_an_ordinary_element_is_reported() {
    for (html, source, carrier) in [
        (
            r#"<a href="/x" data-carve-footnote-label="a">b</a>"#,
            "[b](/x)\n",
            "data-carve-footnote-label",
        ),
        (
            "<ul><li data-carve-inline-footnote>x</li></ul>",
            "- x\n",
            "data-carve-inline-footnote",
        ),
        (
            "<p data-carve-inline-footnote>x</p>",
            "x\n",
            "data-carve-inline-footnote",
        ),
        (
            r#"<a href="/x" data-carve-snippet-mark>b</a>"#,
            "[b](/x)\n",
            "data-carve-snippet-mark",
        ),
    ] {
        let result = Carve::new()
            .import_document(html, &ImportOptions::new(ImportFormat::Html))
            .unwrap();
        assert_eq!(result.source, source, "{html}");
        assert_eq!(result.diagnostics.len(), 1, "{html}");
        assert_eq!(result.diagnostics[0].code, "import-carrier-ignored");
        assert!(
            result.diagnostics[0]
                .message
                .starts_with(&format!("Carrier {carrier} ignored: ")),
            "{html}"
        );
    }
}

#[test]
fn the_carriers_of_a_real_note_stay_silent() {
    for source in [
        "a[^n]\n\n[^n]: b\n",
        "a^[b]\n",
        "a[^n-1] c[^n-1]\n\n[^n-1]: b\n",
    ] {
        let mut options = RenderOptions::default();
        options.roundtrip = true;
        let html = render(source, &options).unwrap();
        let mut from = ImportOptions::new(ImportFormat::Html);
        from.raw_html = true;
        let result = Carve::new().import_document(&html, &from).unwrap();
        assert_eq!(result.source, source);
        assert!(
            result
                .diagnostics
                .iter()
                .all(|entry| entry.code != "import-carrier-ignored"),
            "{source:?}"
        );
    }
}
