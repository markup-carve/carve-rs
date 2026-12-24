//! C2-H-141: the language of a reference wins over that of its definition, in either spelling (carve#8749).
use carve::api::extensions::{self, IndexOptions};
use carve::api::{self, Carve, ImportOptions, RenderOptions};

fn render(source: &str) -> String {
    let html = Carve::new()
        .render(source, &RenderOptions::default())
        .unwrap();
    html.trim().to_owned()
}

#[test]
fn the_language_of_a_reference_wins() {
    let definition = "\n\n[l]: /u {:en}";
    for (reference, html) in [
        ("[a][l]{lang=fr}", "<p><a href=\"/u\" lang=\"fr\">a</a></p>"),
        ("[l][]{lang=fr}", "<p><a href=\"/u\" lang=\"fr\">l</a></p>"),
        ("[a][l]{LANG=fr}", "<p><a href=\"/u\" LANG=\"fr\">a</a></p>"),
        ("[a][l]{lang}", "<p><a href=\"/u\" lang=\"\">a</a></p>"),
        (
            "x ![a][l]{lang=fr}",
            "<p>x <img src=\"/u\" alt=\"a\" lang=\"fr\"></p>",
        ),
        ("![a][l]{lang=fr}", "<img src=\"/u\" alt=\"a\" lang=\"fr\">"),
        (
            "{lang=fr}\n![a][l]",
            "<img src=\"/u\" alt=\"a\" lang=\"fr\">",
        ),
        (
            "[a][l]{k=1}",
            "<p><a href=\"/u\" lang=\"en\" k=\"1\">a</a></p>",
        ),
        (
            "[a](/u){:en}{lang=fr}",
            "<p><a href=\"/u\" lang=\"en\">a</a></p>",
        ),
        (
            "{:en}\n![a](y.png){lang=fr}",
            "<img src=\"y.png\" alt=\"a\" lang=\"en\">",
        ),
    ] {
        assert_eq!(
            render(&format!("{reference}{definition}")),
            html,
            "{reference}"
        );
    }
    assert_eq!(
        render("[a][l]{:fr}\n\n[l]: /u {lang=en}"),
        "<p><a href=\"/u\" lang=\"fr\">a</a></p>"
    );
}

#[test]
fn a_roundtrip_render_gives_the_definition_back() {
    let mut render = carve::options::RenderOptions::default();
    render.roundtrip = true;
    let mut import = ImportOptions::default();
    import.raw_html = true;
    for (reference, definition) in [
        ("{lang=fr}", "{:en}"),
        ("{lang}", "{:en}"),
        ("{lang=en_US}", "{:en}"),
        ("{lang=en_US}", "{:en lang=en_US}"),
    ] {
        let source = format!("[a][l]{reference}\n\n[l]: /u {definition}\n");
        let html = carve::render(&source, &render);
        let read = api::import_document(&html, &import).unwrap();
        assert!(read.diagnostics.is_empty(), "{:?}", read.diagnostics);
        assert!(
            read.source.contains(&format!("{definition}\n[l]: /u")),
            "{}",
            read.source
        );
        assert_eq!(carve::render(&read.source, &render), html);
    }
}

#[test]
fn the_index_budget_counts_the_language_that_is_written() {
    let long = "a".repeat(12_000);
    let links = |reference: &str, language: &str| {
        let mut host = Carve::new();
        host.register(extensions::index(IndexOptions::default()))
            .unwrap();
        let source = format!(
            ":index[[a][l]{reference}]\n\n[l]: /u {{:{language}}}\n{}",
            "\n::: index\n:::\n".repeat(200)
        );
        let html = host.render(&source, &RenderOptions::default()).unwrap();
        html.matches("class=\"index-backref\"").count()
    };
    assert_eq!(links("{lang=fr}", &long), 200);
    assert!(links(&format!("{{lang={long}}}"), "en") < 200);
}
