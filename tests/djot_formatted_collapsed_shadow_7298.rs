//! carve#7298: an unresolved collapsed Djot reference with a formatted label
//! stays literal when the key the writer spells names a heading (C2-I-084).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn import(source: &str) -> carve::api::Imported {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds")
}

fn render(source: &str) -> String {
    Carve::new().render(source, &Options::default()).unwrap()
}

#[test]
fn a_formatted_collapsed_reference_stays_text() {
    let result = import("# a\0\n\n[_a_\u{FFFD}][]");
    assert_eq!(result.source, "= a\u{FFFD}\n\n\\[/a/\u{FFFD}]\\[]\n");
    let codes: Vec<_> = result
        .diagnostics
        .iter()
        .map(|d| (d.code.as_str(), d.message.as_str()))
        .collect();
    assert_eq!(
        codes,
        [(
            "structure-unspellable",
            "An unresolved Djot reference loses its link element."
        )]
    );
    assert_eq!(
        render(&result.source),
        "<section id=\"a\u{FFFD}\">\n  <h1>a\u{FFFD}</h1>\n  <p>[<em>a</em>\u{FFFD}][]</p>\n</section>"
    );
}

#[test]
fn every_label_formatting_stays_shadowed() {
    for (label, written, html) in [
        ("*a*\u{FFFD}", "*a*\u{FFFD}", "<strong>a</strong>\u{FFFD}"),
        ("`a`\u{FFFD}", "`a`\u{FFFD}", "<code>a</code>\u{FFFD}"),
        ("~a~\u{FFFD}", "{,a,}\u{FFFD}", "<sub>a</sub>\u{FFFD}"),
        ("{=a=}\u{FFFD}", "{=a=}\u{FFFD}", "<mark>a</mark>\u{FFFD}"),
    ] {
        let result = import(&format!("# a\0\n\n[{label}][]"));
        assert_eq!(
            result.source,
            format!("= a\u{FFFD}\n\n\\[{written}]\\[]\n"),
            "{label:?}"
        );
        assert_eq!(result.diagnostics.len(), 1, "{label:?}");
        assert!(
            render(&result.source).contains(&format!("<p>[{html}][]</p>")),
            "{label:?}"
        );
    }
}
