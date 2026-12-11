//! carve#7441: `data-carve-ref-attrs` carries the attributes a definition merged into a
//! reference through a roundtrip render and HTML import (C2-H-224, C2-H-225).

use carve::api::{self, ImportOptions};
use carve::options::RenderOptions;

fn roundtrip(src: &str) -> String {
    let mut opts = RenderOptions::default();
    opts.roundtrip = true;
    carve::render(src, &opts)
}

fn import(html: &str) -> (String, Vec<String>) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    let codes = result
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    (result.source, codes)
}

const IGNORED: &str = "import-carrier-ignored";

#[test]
fn c2_h_224_a_reference_names_the_attributes_of_its_definition() {
    assert_eq!(
        roundtrip("[a] and [b][a]{#i k=2}\n\n{.c k=1}\n[a]: /u"),
        "<p><a href=\"/u\" data-carve-ref=\"a\" data-carve-ref-shortcut data-carve-ref-attrs=\"{.c k=1}\" \
         class=\"c\" k=\"1\">a</a> and <a href=\"/u\" data-carve-ref=\"a\" data-carve-ref-attrs=\"{.c k=1}\" \
         id=\"i\" class=\"c\" k=\"2\">b</a></p>"
    );
    assert_eq!(
        carve::render("[a]\n\n{.c}\n[a]: /u", &RenderOptions::default()),
        "<p><a href=\"/u\" class=\"c\">a</a></p>"
    );
    assert_eq!(
        roundtrip("[a]\n\n[a]: /u"),
        "<p><a href=\"/u\" data-carve-ref=\"a\" data-carve-ref-shortcut>a</a></p>"
    );
}

#[test]
fn c2_h_225_unchanged_roundtrip_html_gives_back_the_source_tree() {
    for src in [
        "[a]: /url\n  \"Title\"\n  {.c}\n\nSee [a].\n",
        "[a] and [b][a]{#i .d k=2}\n\n{.c k=1}\n[a]: /u\n",
        "![a] x ![b][a]{:fr}\n\n{#d .c :de k=\"v w\"}\n[a]: /i.png\n",
        "[a][]\n\n{.c .d}\n[a]: /u\n",
    ] {
        let html = roundtrip(src);
        let (source, codes) = import(&html);
        assert!(codes.is_empty(), "{src:?}: {codes:?}");
        assert_eq!(roundtrip(&source), html, "{src:?}");
    }
}

#[test]
fn c2_h_185_an_attribute_that_makes_the_shortcut_a_span_leaves_a_full_reference() {
    assert_eq!(
        import(
            "<p>x <a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-shortcut=\"\" id=\"r\">b</a></p>"
        ),
        ("x [b][b]{#r}\n\n[b]: /u\n".into(), vec![IGNORED.into()])
    );
    assert_eq!(
        import(
            "<p>See <a href=\"/url\" title=\"Title\" data-carve-ref=\"a\" data-carve-ref-shortcut \
             data-carve-ref-attrs=\"{.c}\" class=\"c\">a</a>.</p>"
        ),
        ("See [a].\n\n{.c}\n[a]: /url \"Title\"\n".into(), vec![])
    );
}

#[test]
fn c2_h_186_a_faulty_carrier_is_ignored() {
    for (html, expected) in [
        (
            "<p><a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{.c\" class=\"c\">x</a></p>",
            "[x][b]{.c}\n\n[b]: /u\n",
        ),
        (
            "<p><a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{}\" class=\"c\">x</a></p>",
            "[x][b]{.c}\n\n[b]: /u\n",
        ),
        (
            "<p><a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{.c}\" class=\"d c\">x</a></p>",
            "[x][b]{.d .c}\n\n[b]: /u\n",
        ),
        (
            "<p><a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{#d}\">x</a></p>",
            "[x][b]\n\n[b]: /u\n",
        ),
        (
            "<p><a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{:de}\">x</a></p>",
            "[x][b]\n\n[b]: /u\n",
        ),
        (
            "<p><a href=\"/u\" data-carve-ref-attrs=\"{.c}\" class=\"c\">x</a></p>",
            "[x](/u){.c}\n",
        ),
        (
            "<p><a href=\"https://e.org\" data-carve-autolink data-carve-ref-attrs=\"{.c}\">https://e.org</a></p>",
            "<https://e.org>\n",
        ),
    ] {
        assert_eq!(
            import(html),
            (expected.into(), vec![IGNORED.into()]),
            "{html}"
        );
    }
}

#[test]
fn c2_h_192_the_first_element_of_a_key_decides_the_definition() {
    assert_eq!(
        import(
            "<p><a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{.c}\" class=\"c\">x</a> \
             <a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{.d}\" class=\"d\">y</a></p>"
        )
        .0,
        "[x][b] [y][b]{.d}\n\n{.c}\n[b]: /u\n"
    );
    assert_eq!(
        import(
            "<p><a href=\"/u\" data-carve-ref=\"b\">x</a> \
             <a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{.c}\" class=\"c\">y</a></p>"
        )
        .0,
        "[x][b] [y][b]{.c}\n\n[b]: /u\n"
    );
}

#[test]
fn c2_h_225_carrier_keys_follow_what_the_elements_hold() {
    assert_eq!(
        import("<p><a href=\"/u\" data-carve-ref=\"b\" data-carve-ref-attrs=\"{k=1 m=2}\" m=\"2\">x</a></p>").0,
        "[x][b]\n\n{m=2}\n[b]: /u\n"
    );
    assert_eq!(
        import(&roundtrip("![a][r] [x][r]\n\n{alt=foo}\n[r]: /u")).0,
        "![a][r] [x][r]{alt=foo}\n\n[r]: /u\n"
    );
    assert_eq!(
        import(&roundtrip("[x][r]{k=1}\n\n{k=1}\n[r]: /u")).0,
        "[x][r]\n\n{k=1}\n[r]: /u\n"
    );
}

#[test]
fn c2_h_225_without_a_rebuilt_definition_the_attributes_stay_on_the_reference() {
    assert_eq!(
        import("<p><a data-carve-ref=\"b\" data-carve-ref-attrs=\"{.c}\" class=\"c d\">x</a></p>")
            .0,
        "[x][b]{.c .d}\n"
    );
    assert_eq!(
        import(&roundtrip(
            "[Intro][]\n\n{.c}\n[Intro]: #intro\n\n{#intro}\n# Intro"
        ))
        .0,
        "[Intro][]{.c}\n\n{#intro}\n= Intro\n"
    );
    assert_eq!(
        import("<p><a href=\"/u\" data-carve-ref=\"a[b\" data-carve-ref-attrs=\"{.c}\" class=\"c\">x</a></p>").0,
        "[x](/u){.c}\n"
    );
    assert_eq!(
        import(
            "<div class=\"line-block\" data-carve-line-block><p><a href=\"#intro\" data-carve-ref=\"intro\" \
             data-carve-ref-attrs=\"{.c}\" class=\"c\">x<br>y</a></p></div>\
             <section data-carve-explicit-id id=\"intro\"><h1>intro</h1></section>"
        )
        .0,
        "::: |\n[x][intro]{.c}\n[y][intro]{.c}\n:::\n\n{#intro}\n= intro\n"
    );
}
