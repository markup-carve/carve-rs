use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

#[test]
fn nested_and_sibling_span_forests_keep_their_brackets() {
    let cases = [
        (
            "<p><span title=\"a\">[ </span><span title=\"b\">[ </span></p>\n",
            "[\\[ ]{title=a}[\\[ ]{title=b}\n",
        ),
        (
            "<p><span title=\"a\">[ <span title=\"b\">[ </span></span></p>\n",
            "[\\[ [\\[ ]{title=b}]{title=a}\n",
        ),
    ];
    for (html, expected) in cases {
        let imported = Carve::new()
            .import_from(
                html,
                ImportFormat::Html,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .expect("HTML import succeeds");
        assert_eq!(imported.source, expected);
        assert!(imported.diagnostics.is_empty());
    }
}
