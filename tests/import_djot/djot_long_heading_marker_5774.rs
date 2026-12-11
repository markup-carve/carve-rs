//! A heading marker longer than `u16::MAX` reads like any level above 6 instead of panicking.
use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(input: &str) -> (String, Vec<String>) {
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds");
    let messages = imported
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect();
    (imported.source, messages)
}

#[test]
fn heading_markers_past_u16_import_as_spans() {
    for level in [7, 65_535, 65_536, 70_000] {
        let input = format!("{} Title\n", "#".repeat(level));
        let (source, messages) = import(&input);
        assert_eq!(source, "[Title]{}\n", "level {level}");
        let expected = format!("HTML h{level} read as a span");
        assert!(
            messages.iter().any(|m| m == &expected),
            "level {level}: {messages:?}"
        );
    }
}

#[test]
fn heading_marker_in_a_quote_does_not_panic() {
    let input = format!("> {} Title\n", "#".repeat(65_536));
    let (source, _) = import(&input);
    assert_eq!(source, "> [Title]{}\n");
}
