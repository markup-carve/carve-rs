use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("import")
        .source
}

#[test]
fn references_and_unmatched_brackets_preserve_email_boundaries() {
    let cases = [
        (
            "&#x61;aBcx@q.r.st\\_",
            "a[aBcx@q.r.st](mailto:aBcx@q.r.st)_\n",
        ),
        ("- [\\+Bca@q.r.st", "- [[+Bca@q.r.st](mailto:+Bca@q.r.st)\n"),
        ("&#x61;a\\+@x.com", "a[a+\\@x.com](mailto:a+@x.com)\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(import(input), expected, "{input:?}");
    }
}
