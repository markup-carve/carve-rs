use carve::api::{HtmlImportOptions, import_document};

#[test]
fn trial_definitions_do_not_resolve_shortcuts() -> Result<(), Box<dyn std::error::Error>> {
    for (html, expected) in [
        (
            "<p>[a]: /url\r  “Title”\r\rSee [a].\r</p>",
            "\\[a]: \\/url\n“Title”\nSee [a].\n",
        ),
        (
            "<p>[a]: /u\nSee [a] [b].</p>",
            "\\[a]: \\/u\nSee [a] [b].\n",
        ),
        ("<p>[a]: /u\n[a] [b]</p>", "\\[a]: \\/u\n\\[a] [b]\n"),
    ] {
        assert_eq!(
            import_document(html, HtmlImportOptions::default())?.source,
            expected
        );
    }
    Ok(())
}
