use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(input: &str, format: ImportFormat) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(format))
        .expect("import succeeds")
        .source
}

#[test]
fn escaped_closing_quote_keeps_definition_as_text() {
    let input = "[foo]: /u 'a\\'\n\n[foo]\n";
    let expected = "\\[foo]: \\/u \\'a\\'\n\n[foo]\n";
    assert_eq!(imported(input, ImportFormat::Markdown), expected);
    assert_eq!(imported(input, ImportFormat::Gfm), expected);
}
