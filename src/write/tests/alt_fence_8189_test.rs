use crate::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn imported_alt_fence_variants_keep_the_image() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Carve::new();
    let options = ImportOptions::new(ImportFormat::Html);
    for index in 0..1000 {
        let marker = if index % 2 == 0 { ":" } else { "%" }.repeat(3 + index % 5);
        let html = format!("<p><img src=\"u\" alt=\"a{index}\n{marker} c\"></p>");
        let result = engine.import_document(&html, &options)?;
        assert_eq!(result.source, format!("![a{index}\n\\{marker} c](u)\n"));
        assert!(
            result
                .diagnostics
                .iter()
                .all(|entry| entry.code != "structure-unspellable")
        );
    }
    let near_miss = engine.import_document("<p><img src=\"u\" alt=\"a\n%% c\"></p>", &options)?;
    assert_eq!(near_miss.source, "![a\n%% c](u)\n");
    let tail = engine.import_document(
        "<p>p</p><img src=\"/o\" alt=\"a\n:::\" data-carve-ref=\"r\">",
        &options,
    )?;
    assert_eq!(tail.source, "p\n\n![a\n:::][r]\n\n[r]: /o\n");
    Ok(())
}
