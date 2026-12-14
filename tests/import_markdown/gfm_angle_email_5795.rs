use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn escaped_angle_email_has_no_autolink_assessment() {
    let imported = Carve::new()
        .import_document(
            "<foo\\+@bar.example.com>",
            &ImportOptions::new(ImportFormat::Gfm),
        )
        .expect("import");
    assert_eq!(
        imported.source,
        "<[foo+\\@bar.example.com](mailto:foo+@bar.example.com)>\n"
    );
    let codes: Vec<_> = imported
        .diagnostics
        .iter()
        .map(|d| d.code.as_str())
        .collect();
    assert_eq!(codes, ["markdown-paragraph"]);

    let uri = Carve::new()
        .import_document(
            "<mailto:foo@bar.com\\path>",
            &ImportOptions::new(ImportFormat::Gfm),
        )
        .expect("import URI");
    assert!(
        uri.diagnostics
            .iter()
            .any(|d| d.code == "markdown-autolink")
    );

    let prefixes = ["", "x ", "> ", "- ", "1. "];
    let suffixes = ["", " tail"];
    let escapes = ['+', '_', '-', '.'];
    for i in 0..1000 {
        let input = format!(
            "{}<foo{}\\{}@bar.example.com>{}",
            prefixes[i % prefixes.len()],
            i,
            escapes[(i / 5) % escapes.len()],
            suffixes[(i / 20) % suffixes.len()]
        );
        let result = Carve::new()
            .import_document(&input, &ImportOptions::new(ImportFormat::Gfm))
            .expect("import variant");
        assert!(
            result
                .diagnostics
                .iter()
                .all(|d| d.code != "markdown-autolink"),
            "{input:?}"
        );
    }
}
