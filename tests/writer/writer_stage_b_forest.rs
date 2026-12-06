use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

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
        let host = Carve::new();
        let original = host
            .render_tree(&imported.tree, &Options::default())
            .expect("imported tree renders");
        let read_back = host
            .render(imported.source.as_str(), &Options::default())
            .expect("written source renders");
        assert_eq!(read_back, original);
    }
}
