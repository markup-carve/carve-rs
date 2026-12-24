//! carve#8718: snippet carriers in a `<pre>` beside page breaks (C2-M-014, C2-M-124).
use carve::api::{ImportAdapter, ImportOptions, import_document};

const USE: &str = r#"<span data-carve-snippet="1:inline:$a"></span>"#;

/// The source of `first` with one carrier, in front of a paragraph with a second carrier and a page break.
fn import(first: &str) -> String {
    let mut options = ImportOptions::default();
    options.adapter = ImportAdapter::Word;
    let html = format!(
        r#"{}<p>{USE}<br style="break-before:page"></p>"#,
        first.replace("USE", USE)
    );
    import_document(&html, &options)
        .unwrap_or_else(|error| panic!("{html}: {error}"))
        .source
}

#[test]
fn a_carrier_in_an_inline_pre_takes_its_ordinal() {
    for (html, expected) in [
        (r#"<a href="x"><pre>USE</pre></a>"#, "[[{{ $a }}]{}](x)"),
        ("<h2><pre>USE</pre></h2>", "== [{{ $a }}]{}"),
        ("<p>USE</p>", "{{ $a }}"),
    ] {
        assert_eq!(
            import(html),
            format!("{expected}\n\n{{.page-break}}\n***\n"),
            "{html}"
        );
    }
}

#[test]
fn a_carrier_in_a_code_block_takes_no_ordinal() {
    assert_eq!(
        import("<div><pre>USEx</pre></div>"),
        ":::\n```\nx\n```\n:::\n\n{{ $a }}\n"
    );
}
