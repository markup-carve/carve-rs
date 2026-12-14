use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn directive_titles_parse_links_references_and_code() {
    for (input, expected) in [
        (
            ":::note[See [a](/x) and [r]]\nB\n:::\n\n[r]: /u\n",
            "::: note \"See [a](/x) and [r](/u)\"\nB\n:::\n\n[r]: /u\n",
        ),
        (
            ":::note[Head `c`]\nB\n:::\n",
            "::: note \"Head `c`\"\nB\n:::\n",
        ),
        (
            ":::note[[a]: /url]\nB\n:::\n",
            "::: note \"[a]: /url\"\nB\n:::\n",
        ),
        (
            ":::note[<b>one &amp; two</b>]\nB\n:::\n",
            "::: note \"*one & two*\"\nB\n:::\n",
        ),
    ] {
        let result = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(result.source, expected);
    }
}
