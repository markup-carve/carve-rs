//! carve#7231: a Djot reference djot.js leaves unresolved stays literal when
//! NUL replacement (C2-B-218) makes its key name a heading (C2-I-084).

use crate::written_source::written_as;
use carve::api::{Carve, ImportFormat, ImportOptions, RenderOptions};

fn import(source: &str) -> String {
    Carve::new()
        .import_document(source, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

#[test]
fn a_shadowed_collapsed_reference_stays_text() {
    let source = import("# a\0\n\n[a\u{FFFD}][]");
    assert_eq!(source, "= a\u{FFFD}\n\n\\[a\u{FFFD}]\\[]\n");
    assert_eq!(
        Carve::new()
            .render(&source, &RenderOptions::default())
            .unwrap(),
        "<section id=\"a\u{FFFD}\">\n  <h1>a\u{FFFD}</h1>\n  <p>[a\u{FFFD}][]</p>\n</section>"
    );
}

#[test]
fn a_shadowed_full_reference_keeps_its_label_formatting() {
    assert_eq!(
        import("# a\0\n\n[*x*][a\u{FFFD}]"),
        "= a\u{FFFD}\n\n\\[*x*]\\[a\u{FFFD}]\n"
    );
}

#[test]
fn attached_attributes_stay_literal() {
    for (input, written) in [
        ("[*x*][a\u{FFFD}]{.c}", "\\[*x*]\\[a\u{FFFD}]{.c}"),
        ("[x][a\u{FFFD}]{.c}{oops}", "\\[x]\\[a\u{FFFD}]{.c}{oops}"),
        (
            "[x][a\u{FFFD}]{title=\"][\"}",
            "\\[x]\\[a\u{FFFD}]{title=\"][\"}",
        ),
    ] {
        let expected = format!("= a\u{FFFD}\n\n{written}\n");
        let source = import(&format!("# a\0\n\n{input}"));
        assert_eq!(written_as(&source, &expected), expected, "{input:?}");
    }
}

#[test]
fn an_unshadowed_reference_keeps_the_reference_form() {
    assert_eq!(import("# b\n\n[a][]"), "= b\n\n[a][]\n");
    assert_eq!(
        import("# a\0\n\n![a\u{FFFD}][]"),
        "= a\u{FFFD}\n\n![a\u{FFFD}][]\n"
    );
}
