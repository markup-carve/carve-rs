use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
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
