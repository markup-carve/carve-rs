//! C2-W-016, C2-W-124: a code span over a blank line inside an imported stanza is written with spaces and reported once,
//! at its value (carve-rs#5354), also when the line after its blank line starts with a no-break space.
use carve::api::{self, ImportOptions};

#[test]
fn a_code_span_with_a_blank_line_in_a_stanza_is_reported_once_at_its_value() {
    for html in [
        "<div class=\"line-block\" data-carve-line-block=\"\"><p><code>a\n\nb</code></p></div>",
        "<div class=\"line-block\" data-carve-line-block=\"\"><p><code>a\n\n&nbsp;x</code></p></div>",
    ] {
        let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
        let entries: Vec<(String, Option<String>)> = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.code.to_string().ends_with("-unspellable"))
            .map(|entry| (entry.code.to_string(), entry.path.clone()))
            .collect();
        assert_eq!(
            entries,
            [(
                "field-unspellable".to_owned(),
                Some("/children/0/children/0/children/0/value".to_owned())
            )],
            "{html}"
        );
    }
}
