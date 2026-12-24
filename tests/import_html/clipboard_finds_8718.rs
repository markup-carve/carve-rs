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
        (
            r#"<a href="x"><pre data-carve-snippet="1:inline:$a">x</pre></a>"#,
            "[{{ $a }}](x)",
        ),
        ("<h2><pre>USE</pre></h2>", "== [{{ $a }}]{}"),
        ("<p>USE</p>", "{{ $a }}"),
        (
            r#"<div><p class="div-label" style="break-before:page">USEx</p></div>"#,
            ":::\n{.page-break}\n***\n\n{.div-label}\n{{ $a }}x\n:::",
        ),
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

#[test]
fn a_carrier_the_reader_does_not_reach_takes_no_ordinal() {
    let second = r#"<p data-carve-snippet="1:block:$b" style="break-before:page"></p>"#;
    let mut options = ImportOptions::default();
    options.adapter = ImportAdapter::Word;
    for (first, expected) in [
        ("<table><tr><td><pre>USEx</pre></td></tr></table>", "| x |"),
        (
            r##"<p>a<a role="doc-noteref" href="#fn1">USE</a></p>"##,
            "a[^1]",
        ),
        (
            r##"<p>a<a data-carve-xref="y" href="#y">USE</a></p>"##,
            "a</#y>",
        ),
        ("<ul>USE<li>a</li></ul>", "- a"),
        (
            r#"<p style="mso-list:l0 level1 lfo1"><span style="mso-list:Ignore">1.USE</span>a</p>"#,
            ". a",
        ),
    ] {
        let html = first.replace("USE", USE) + second;
        let got = import_document(&html, &options)
            .unwrap_or_else(|error| panic!("{html}: {error}"))
            .source;
        assert_eq!(
            got,
            format!("{expected}\n\n{{.page-break}}\n***\n\n{{{{ $b }}}}\n"),
            "{html}"
        );
    }
}
