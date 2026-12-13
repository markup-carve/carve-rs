//! carve#8177: a definition's authored `lang` key in `data-carve-ref-attrs` stays a key of the
//! definition, distinct from its language part (C2-A-037, C2-H-225).

use carve::api::{self, ImportOptions};
use carve::options::RenderOptions;

fn import(html: &str) -> api::Imported {
    let mut opts = ImportOptions::default();
    opts.raw_html = true;
    api::import_document(html, &opts).expect("import")
}

fn roundtrip(src: &str) -> String {
    let mut opts = RenderOptions::default();
    opts.roundtrip = true;
    import(&carve::render(src, &opts)).source
}

#[test]
fn c2_a_037_the_authored_lang_key_stays_on_the_definition() {
    let result = import(
        "<p><a href=\"/d\" data-carve-ref=\"r\" data-carve-ref-attrs=\"{.c lang=de}\" class=\"c\" lang=\"de\">x</a></p>",
    );
    assert_eq!(result.source, "[x][r]\n\n{.c lang=de}\n[r]: /d\n");
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn c2_h_225_roundtrip_keeps_lang_keys_and_language_parts_apart() {
    for (src, expected) in [
        (
            "[x][r]\n\n{.c lang=de}\n[r]: /d\n",
            "[x][r]\n\n{.c lang=de}\n[r]: /d\n",
        ),
        (
            "[x][r]\n\n{.c :de}\n[r]: /d\n",
            "[x][r]\n\n{.c :de}\n[r]: /d\n",
        ),
        (
            "![x][r] [r][] [r]\n\n{k=1 lang=de}\n[r]: /d \"T\"\n",
            "![x][r] [r][] [r]\n\n{k=1 lang=de}\n[r]: /d \"T\"\n",
        ),
        (
            "[x][r]{.e} and [y][r]{lang=de}\n\n{#i lang=de}\n[r]: /d\n",
            "[x][r]{.e} and [y][r]\n\n{#i lang=de}\n[r]: /d\n",
        ),
        (
            "[x][r]{:fr} and [y][r]\n\n{.c lang=de}\n[r]: /d\n",
            "[x][r]{:fr} and [y][r]{:de}\n\n{.c}\n[r]: /d\n",
        ),
        (
            "[x][r]{:de} and [y][r]\n\n{.c lang=de :fr}\n[r]: /d\n",
            "[x][r]{:de} and [y][r]\n\n{.c :fr}\n[r]: /d\n",
        ),
    ] {
        assert_eq!(roundtrip(src), expected, "source {src:?}");
    }
}

#[test]
fn c2_a_035_a_repeated_carrier_key_keeps_its_last_value() {
    for (carrier, held, expected) in [
        (
            "{lang=de lang=de}",
            "lang=\"de\"",
            "[x][r]\n\n{lang=de}\n[r]: /d\n",
        ),
        (
            "{lang=de lang=fr}",
            "lang=\"fr\"",
            "[x][r]\n\n{lang=fr}\n[r]: /d\n",
        ),
        ("{K=1 k=2}", "k=\"2\"", "[x][r]\n\n{K=2}\n[r]: /d\n"),
    ] {
        let html = format!(
            "<p><a href=\"/d\" data-carve-ref=\"r\" data-carve-ref-attrs=\"{carrier}\" {held}>x</a></p>"
        );
        assert_eq!(import(&html).source, expected, "carrier {carrier}");
    }
}
