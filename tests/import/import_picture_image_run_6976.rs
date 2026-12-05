//! carve#6976: a `<picture>` stands as its `<img>` in the image-run test of
//! Exception C2-M-013 (CC-2523 to CC-2526).
use carve::api::{self, ImportOptions};

fn import(html: &str) -> (String, Vec<String>) {
    let got = api::import_document(html, &ImportOptions::default()).unwrap();
    let codes = got.diagnostics.iter().map(|d| d.code.to_string()).collect();
    (got.source, codes)
}

#[test]
fn picture_in_a_paragraph_is_an_image_paragraph() {
    let (source, codes) =
        import(r#"<p><picture><source srcset="a.webp"><img src="a.png" alt="A"></picture></p>"#);
    assert_eq!(source, "![A](a.png)\n");
    assert!(!codes.iter().any(|c| c == "field-unspellable"), "{codes:?}");
}

#[test]
fn bare_picture_is_an_image_paragraph() {
    let (source, codes) =
        import(r#"<picture><source srcset="b.webp"><img src="b.png" alt="B"></picture>"#);
    assert_eq!(source, "![B](b.png)\n");
    assert_eq!(codes, ["import-element-mapped", "import-element-dropped"]);
}

#[test]
fn two_bare_pictures_are_two_image_paragraphs() {
    let (source, codes) = import(
        "<picture><img src=\"a.png\" alt=\"A\"></picture>\n<picture><img src=\"b.png\" alt=\"B\"></picture>",
    );
    assert_eq!(source, "![A](a.png)\n\n![B](b.png)\n");
    assert!(!codes.iter().any(|c| c == "field-unspellable"), "{codes:?}");
}

#[test]
fn bare_picture_with_text_stays_one_paragraph() {
    let (source, _) = import(r#"<picture><img src="a.png" alt="A"></picture> b"#);
    assert_eq!(source, "![A](a.png) b\n");
}
