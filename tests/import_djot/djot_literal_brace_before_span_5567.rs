use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds")
        .source
}

#[test]
fn literal_brace_before_bracket_span_is_escaped() {
    assert_eq!(imported("{-}\\]{.c}"), "\\{-[}\\]]{.c}\n");
    assert_eq!(imported("{ t}\\]{.c}"), "\\{ [t}\\]]{.c}\n");
    assert_eq!(imported("{-}\\]{.c}\n"), "\\{-[}\\]]{.c}\n");
    assert_eq!(imported("{ t}\\]{.c}\n"), "\\{ [t}\\]]{.c}\n");
}
