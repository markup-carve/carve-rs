use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn any_named_directive_keeps_its_inline_title() {
    for name in ["details", "caution", "important", "aside"] {
        let input = format!(":::{name}[Head]\nB\n:::\n");
        let result = Carve::new()
            .import_document(&input, &ImportOptions::new(ImportFormat::Gfm))
            .unwrap();
        assert_eq!(result.source, format!("::: {name} \"Head\"\nB\n:::\n"));
    }
}

#[test]
fn unclosed_title_stays_text_when_another_directive_enables_parsing() {
    let input = ":::note[H]\nx\n:::\n\n:::tip[Bad\ny\n:::\n";
    let result = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap();
    assert_eq!(
        result.source,
        "::: note \"H\"\nx\n:::\n\n\\:::tip[Bad\ny\n\\:::\n"
    );
}
