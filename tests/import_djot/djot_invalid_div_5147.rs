use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap()
        .source
}

#[test]
fn an_invalid_div_class_stays_paragraph_text() {
    for ending in ["\n", "\r\n"] {
        let input = format!("::: :x{ending}body{ending}:::{ending}");
        assert_eq!(source(&input), "\\::: :x\nbody\n\\:::\n");
    }
}
